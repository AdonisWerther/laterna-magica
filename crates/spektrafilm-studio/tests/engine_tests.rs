use std::path::PathBuf;

use spektrafilm_lut::{LumixPhotoStyle, Lut3D, LutColorSpace, write_lumix_cube};
use spektrafilm_math::colorspace::{SRGB_TO_XYZ_F64, XYZ_TO_REC2020_F64, convert_rgb_linear};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};
use spektrafilm_studio::{
    ExportBackend, StudioEngine, StudioRecipe, UserStore, WorkflowMode,
};

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("data")
}

/// Realistic in-gamut linear sRGB color patches converted into linear Rec.2020 working space.
fn synthetic_patches(w: u32, h: u32) -> ImageBuf {
    let mut img = ImageBuf::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let srgb_lin = [
                0.15 + 0.55 * (x as f64 / w as f64),
                0.18 + 0.45 * (y as f64 / h as f64),
                0.22 + 0.40 * (((x + y) % w) as f64 / w as f64),
            ];
            let rec2020 = convert_rgb_linear(srgb_lin, &SRGB_TO_XYZ_F64, &XYZ_TO_REC2020_F64);
            img.set(
                x,
                y,
                [
                    from_f64(rec2020[0]),
                    from_f64(rec2020[1]),
                    from_f64(rec2020[2]),
                ],
            );
        }
    }
    img
}

#[test]
fn test_mode3_identity_lut_and_color_preserving_grain() {
    let base = std::env::temp_dir().join(format!("sf_engine_m3_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let store = UserStore::new(&base);
    let lut_file = base.join("identity.cube");
    write_lumix_cube(&Lut3D::identity(5), Some("STD"), &lut_file).unwrap();
    let lut_entry = store.import_lut(&lut_file).unwrap();

    let engine = StudioEngine::new(data_dir()).expect("init engine");
    let src = synthetic_patches(32, 32);

    // 1. Mode 3 with identity LUT and zero FX -> near-exact identity roundtrip
    let mut recipe = StudioRecipe::default();
    recipe.mode = WorkflowMode::LutPlusAnalogOptics;
    recipe.lut.lut_id = Some(lut_entry.id.clone());
    recipe.lut.strength = 1.0;
    recipe.lut.input_space = LutColorSpace::Srgb;
    recipe.runtime.film_render.grain.active = false;
    recipe.runtime.film_render.halation.active = false;
    recipe.runtime.camera.diffusion_filter.active = false;
    recipe.preconditioning.softening_sigma = 0.0;
    recipe.preconditioning.highlight_headroom = 0.0;

    let clean = engine
        .render_image(&src, &recipe, &store, None, Some(ExportBackend::CpuF64))
        .expect("clean mode3 render");
    assert_eq!(clean.linear_rec2020.width, 32);
    assert_eq!(clean.linear_rec2020.height, 32);
    let max_diff = clean
        .linear_rec2020
        .data
        .iter()
        .zip(src.data.iter())
        .map(|(&a, &b)| (to_f64(a) - to_f64(b)).abs())
        .fold(0.0_f64, f64::max);
    assert!(max_diff < 1e-3, "mode3 identity drift too high: {max_diff}");

    // 2. Enable physical grain -> variance increases while mean RGB color stays faithful
    recipe.runtime.film_render.grain.active = true;
    let grained = engine
        .render_image(&src, &recipe, &store, None, Some(ExportBackend::CpuF64))
        .expect("grained mode3 render");
    let mut mean_clean = [0.0_f64; 3];
    let mut mean_grain = [0.0_f64; 3];
    let mut sum_sq_diff = 0.0_f64;
    let n = src.pixel_count() as f64;
    for (p0, p1) in clean
        .linear_rec2020
        .pixels()
        .zip(grained.linear_rec2020.pixels())
    {
        for c in 0..3 {
            let v0 = to_f64(p0[c]);
            let v1 = to_f64(p1[c]);
            mean_clean[c] += v0 / n;
            mean_grain[c] += v1 / n;
            sum_sq_diff += (v1 - v0) * (v1 - v0);
        }
    }
    let rms_diff = (sum_sq_diff / (n * 3.0)).sqrt();
    assert!(rms_diff > 0.002, "grain had no visible effect: rms={rms_diff}");
    for c in 0..3 {
        let drift = (mean_grain[c] - mean_clean[c]).abs();
        assert!(
            drift < 0.02,
            "mode3 grain drifted mean color on ch {c}: clean={} grain={}",
            mean_clean[c],
            mean_grain[c]
        );
    }

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_mode1_and_mode2_full_resolution_preserved_and_preconditioning() {
    let base = std::env::temp_dir().join(format!("sf_engine_m12_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let store = UserStore::new(&base);
    let lut_file = base.join("warm.cube");
    let mut warm = Lut3D::identity(5);
    for px in &mut warm.table {
        px[0] = (px[0] * 1.05).min(1.0);
        px[2] *= 0.90;
    }
    write_lumix_cube(&warm, Some("STD"), &lut_file).unwrap();
    let lut_entry = store.import_lut(&lut_file).unwrap();

    let engine = StudioEngine::new(data_dir()).expect("init engine");
    let src = synthetic_patches(40, 28);

    // Mode 1: Pure Spektrafilm at 100% original resolution
    let mut r1 = StudioRecipe::default();
    r1.mode = WorkflowMode::Spektrafilm;
    r1.film_profile = "kodak_portra_400".into();
    r1.runtime.film_render.grain.active = false;
    r1.runtime.film_render.halation.active = false;
    r1.preconditioning.softening_sigma = 0.6;
    r1.preconditioning.highlight_headroom = 0.4;

    let out1 = engine
        .render_image(&src, &r1, &store, None, Some(ExportBackend::CpuF64))
        .expect("mode1 render");
    assert_eq!(out1.linear_rec2020.width, 40);
    assert_eq!(out1.linear_rec2020.height, 28);
    assert!(out1.linear_rec2020.data.iter().all(|&v| v.is_finite()));

    // Mode 2: Spektrafilm + Lumix LUT stacked at 50% strength
    let mut r2 = r1.clone();
    r2.mode = WorkflowMode::SpektrafilmPlusLut;
    r2.lut.lut_id = Some(lut_entry.id);
    r2.lut.strength = 0.5;
    let out2 = engine
        .render_image(&src, &r2, &store, None, Some(ExportBackend::CpuF64))
        .expect("mode2 render");
    assert_eq!(out2.linear_rec2020.width, 40);
    assert_eq!(out2.linear_rec2020.height, 28);
    assert!(out2.linear_rec2020.data.iter().all(|&v| v.is_finite()));

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_bake_lumix_lut_s9_valid_cube() {
    let base = std::env::temp_dir().join(format!("sf_engine_bake_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let store = UserStore::new(&base);
    let engine = StudioEngine::new(data_dir()).expect("init engine");

    let mut recipe = StudioRecipe::default();
    recipe.name = "Portra 400 S9".into();
    recipe.film_profile = "kodak_portra_400".into();
    // Even if spatial effects are enabled in the recipe, LUT bake must disable them cleanly
    recipe.runtime.film_render.grain.active = true;
    recipe.runtime.film_render.halation.active = true;

    let out_cube = base.join("portra_s9.cube");
    engine
        .bake_lumix_lut(&recipe, &store, LutColorSpace::VLog, 9, &out_cube)
        .expect("bake lumix cube");
    let parsed = Lut3D::from_file(&out_cube).expect("parse baked cube");
    assert_eq!(parsed.size, 9);
    assert_eq!(parsed.photostyle, Some(LumixPhotoStyle::VLog));
    assert!(parsed
        .table
        .iter()
        .all(|px| px.iter().all(|&v| v.is_finite() && (0.0..=1.0).contains(&v))));

    // Regression (C2): Re-importing the baked V-Log -> display sRGB LUT and applying it
    // via Mode 3 must NOT blow out pixels to ~46x white via vlog_decode!
    let entry = store.import_lut(&out_cube).expect("import baked vlog lut");
    let mut m3 = StudioRecipe::default();
    m3.mode = WorkflowMode::LutPlusAnalogOptics;
    m3.lut.lut_id = Some(entry.id);
    m3.lut.input_space = LutColorSpace::VLog;
    m3.lut.strength = 1.0;
    m3.runtime.film_render.grain.active = false;
    m3.runtime.film_render.halation.active = false;
    let src = synthetic_patches(16, 16);
    let out = engine
        .render_image(&src, &m3, &store, None, Some(ExportBackend::CpuF64))
        .expect("render vlog lut");
    let max_v = out
        .linear_rec2020
        .data
        .iter()
        .map(|&v| to_f64(v))
        .fold(0.0_f64, f64::max);
    assert!(
        max_v <= 1.05,
        "V-Log LUT output blew out above display range: max_v={max_v}"
    );
    let mean_v = out
        .linear_rec2020
        .data
        .iter()
        .map(|&v| to_f64(v))
        .sum::<f64>()
        / out.linear_rec2020.data.len() as f64;
    assert!(
        (0.05..0.85).contains(&mean_v),
        "V-Log LUT output mean out of realistic range: mean_v={mean_v}"
    );

    let _ = std::fs::remove_dir_all(&base);
}
