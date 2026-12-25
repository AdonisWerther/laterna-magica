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

#[test]
fn test_reversal_slide_films_do_not_invert_colors() {
    let base = std::env::temp_dir().join(format!("sf_slide_fix_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let store = UserStore::new(&base);
    let engine = StudioEngine::new(data_dir()).expect("init engine");

    // 32x16 test chart: top-left bright neutral, top-right dark shadow,
    // bottom-left bright red, bottom-right bright blue
    let mut img = ImageBuf::new(32, 16);
    for y in 0..16 {
        for x in 0..32 {
            let srgb = if x < 16 {
                if y < 8 {
                    [0.72, 0.72, 0.72]
                } else {
                    [0.65, 0.12, 0.10]
                }
            } else if y < 8 {
                [0.04, 0.04, 0.04]
            } else {
                [0.08, 0.14, 0.65]
            };
            let rec2020 = convert_rgb_linear(srgb, &SRGB_TO_XYZ_F64, &XYZ_TO_REC2020_F64);
            img.set(x, y, [from_f64(rec2020[0]), from_f64(rec2020[1]), from_f64(rec2020[2])]);
        }
    }

    for slide_stock in [
        "fujifilm_provia_100f",
        "fujifilm_velvia_100",
        "kodak_ektachrome_100",
        "kodak_kodachrome_64",
        "kodak_trix",
    ] {
        let mut recipe = StudioRecipe::default();
        recipe.film_profile = slide_stock.to_string();
        recipe.scan_film = false;
        recipe.runtime.film_render.grain.active = false;
        recipe.runtime.film_render.halation.active = false;

        let out = engine
            .render_image(&img, &recipe, &store, None, Some(ExportBackend::CpuF64))
            .unwrap_or_else(|e| panic!("failed rendering slide film {slide_stock}: {e:#}"));

        let bright_px = out.linear_rec2020.get(4, 4);
        let dark_px = out.linear_rec2020.get(24, 4);
        let bright_luma = (to_f64(bright_px[0]) + to_f64(bright_px[1]) + to_f64(bright_px[2])) / 3.0;
        let dark_luma = (to_f64(dark_px[0]) + to_f64(dark_px[1]) + to_f64(dark_px[2])) / 3.0;

        assert!(
            bright_luma > dark_luma + 0.15,
            "Slide film {slide_stock} appears INVERTED! bright={bright_luma:.4}, dark={dark_luma:.4}"
        );

        if slide_stock != "kodak_trix" {
            let red_px = out.linear_rec2020.get(4, 12);
            let blue_px = out.linear_rec2020.get(24, 12);
            assert!(
                to_f64(red_px[0]) > to_f64(red_px[2]),
                "Slide film {slide_stock} inverted red patch: R={}, B={}",
                to_f64(red_px[0]),
                to_f64(red_px[2])
            );
            assert!(
                to_f64(blue_px[2]) > to_f64(blue_px[0]),
                "Slide film {slide_stock} inverted blue patch: R={}, B={}",
                to_f64(blue_px[0]),
                to_f64(blue_px[2])
            );
        }
    }

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_film_formats_8mm_vs_35mm_and_scanner_light_noise_and_tiling() {
    let base = std::env::temp_dir().join(format!("sf_formats_tiled_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let store = UserStore::new(&base);
    let engine = StudioEngine::new(data_dir()).expect("init engine");

    let mut gray = ImageBuf::new(64, 64);
    for px in gray.pixels_mut() {
        px[0] = from_f64(0.22);
        px[1] = from_f64(0.22);
        px[2] = from_f64(0.22);
    }

    let mut r_8mm = StudioRecipe::default();
    r_8mm.film_profile = "kodak_portra_400".into();
    r_8mm.runtime.camera.film_format_mm = 4.8;
    r_8mm.runtime.film_render.grain.active = true;
    r_8mm.runtime.film_render.halation.active = false;

    let mut r_4x5 = r_8mm.clone();
    r_4x5.runtime.camera.film_format_mm = 120.0;

    let out_8mm = engine
        .render_image(&gray, &r_8mm, &store, None, Some(ExportBackend::CpuF64))
        .expect("8mm render");
    let out_4x5 = engine
        .render_image(&gray, &r_4x5, &store, None, Some(ExportBackend::CpuF64))
        .expect("4x5 render");

    let std_dev = |buf: &ImageBuf| -> f64 {
        let vals: Vec<f64> = buf.data.iter().map(|&v| to_f64(v)).collect();
        let mean = vals.iter().sum::<f64>() / vals.len() as f64;
        (vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / vals.len() as f64).sqrt()
    };
    let s_8mm = std_dev(&out_8mm.linear_rec2020);
    let s_4x5 = std_dev(&out_4x5.linear_rec2020);
    assert!(
        s_8mm > s_4x5 * 1.5,
        "8mm grain should be substantially coarser than 4x5: 8mm={s_8mm:.5}, 4x5={s_4x5:.5}"
    );

    let mut r_tiled = StudioRecipe::default();
    r_tiled.film_profile = "fujifilm_provia_100f".into();
    r_tiled.runtime.film_render.grain.active = false;
    r_tiled.runtime.film_render.halation.active = false;
    r_tiled.scanner_fx.light_noise_amount = 0.25;
    r_tiled.scanner_fx.shadow_noise_amount = 0.20;

    let full = engine
        .render_image(&gray, &r_tiled, &store, None, Some(ExportBackend::CpuF64))
        .expect("full render");
    let tiled = spektrafilm_studio::render_image_tiled(
        &engine,
        &gray,
        &r_tiled,
        &store,
        32,
        8,
        Some(ExportBackend::CpuF64),
        None,
        None,
    )
    .expect("tiled render");
    assert_eq!(tiled.linear_rec2020.width, 64);
    assert_eq!(tiled.linear_rec2020.height, 64);

    let max_tile_diff = full
        .linear_rec2020
        .data
        .iter()
        .zip(tiled.linear_rec2020.data.iter())
        .map(|(&a, &b)| (to_f64(a) - to_f64(b)).abs())
        .fold(0.0_f64, f64::max);
    assert!(
        max_tile_diff < 0.02,
        "Tiled render diverged from full-frame render: max_diff={max_tile_diff:.5}"
    );

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_spektrafilm_profile_updater_import_overlay_and_rollback() {
    use std::io::Write;
    let base = std::env::temp_dir().join(format!("sf_updater_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let store = UserStore::new(&base);
    let overlay = store.spektrafilm_overlay_dir();
    let engine = StudioEngine::new(data_dir()).expect("init engine");

    let sample_src = data_dir().join("profiles").join("kodak_portra_400.json");
    let sample_bytes = std::fs::read(&sample_src).expect("read sample profile");
    let zip_path = base.join("spektrafilm-0.9.0-mock.zip");
    {
        let file = std::fs::File::create(&zip_path).unwrap();
        let mut zw = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();
        zw.start_file("spektrafilm-0.9.0/data/profiles/kodak_future_2027.json", opts)
            .unwrap();
        zw.write_all(&sample_bytes).unwrap();
        zw.start_file("spektrafilm-0.9.0/data/profiles/corrupt_stock.json", opts)
            .unwrap();
        zw.write_all(b"{ not valid profile }").unwrap();
        zw.finish().unwrap();
    }

    let report = spektrafilm_studio::import_spektrafilm_archive(&zip_path, &overlay, Some("v0.9.0"))
        .expect("import archive");
    assert_eq!(report.profiles_imported, 1);
    assert_eq!(report.skipped_invalid, 1);
    assert_eq!(report.profile_ids, vec!["kodak_future_2027".to_string()]);

    let catalog = engine
        .list_film_profile_summaries(Some(&overlay))
        .expect("list merged catalog");
    assert!(
        catalog
            .iter()
            .any(|p| p.id == "kodak_future_2027" && p.is_user_override),
        "Newly imported overlay profile missing from catalog"
    );

    spektrafilm_studio::reset_overlay(&overlay).expect("reset overlay");
    let after_reset = engine
        .list_film_profile_summaries(Some(&overlay))
        .expect("list after reset");
    assert!(!after_reset.iter().any(|p| p.id == "kodak_future_2027"));

    let _ = std::fs::remove_dir_all(&base);
}
