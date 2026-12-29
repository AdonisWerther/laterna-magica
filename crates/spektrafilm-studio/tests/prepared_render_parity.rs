//! Parity tests for the session-scoped `PreparedStudioRender` cache.
//!
//! The cached path may reuse profiles, LUTs and the calibrated film pipeline,
//! but every frame must remain bit-identical to a fresh render.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};
use spektrafilm_studio::{
    ExportBackend, LutPlacement, StudioEngine, StudioRecipe, UserStore, WorkflowMode,
    WorkingColorSpace,
};

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("data")
}

fn temp_store_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "spektrafilm-prepared-test-{tag}-{}-{nanos}",
        std::process::id()
    ))
}

fn synthetic_input(w: u32, h: u32) -> ImageBuf {
    let mut img = ImageBuf::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let fx = x as f64 / (w - 1).max(1) as f64;
            let fy = y as f64 / (h - 1).max(1) as f64;
            img.set(
                x,
                y,
                [
                    from_f64(0.05 + 0.55 * fx),
                    from_f64(0.04 + 0.45 * fy),
                    from_f64(0.06 + 0.30 * (1.0 - fx) * (0.5 + 0.5 * fy)),
                ],
            );
        }
    }
    img
}

fn base_recipe() -> StudioRecipe {
    let mut recipe = StudioRecipe::default();
    recipe.mode = WorkflowMode::Spektrafilm;
    recipe.film_active = true;
    recipe.film_profile = "kodak_portra_400".to_string();
    recipe.scan_film = false;
    recipe.export.backend = ExportBackend::CpuF64;
    recipe.export.output_color_space = WorkingColorSpace::Srgb;
    recipe.runtime.camera.auto_exposure = false;
    recipe.runtime.camera.exposure_compensation_ev = 0.0;
    recipe.runtime.film_render.grain.active = true;
    recipe.vintage_bokeh.active = false;
    recipe.chromatic_aberration.active = false;
    recipe.analog_defects.light_leaks.active = false;
    recipe.analog_defects.scratches.active = false;
    recipe.paper_frame.active = false;
    recipe.double_exposure.active = false;
    recipe.reference_grade.active = false;
    recipe.scanner_fx.light_noise_amount = 0.0;
    recipe.scanner_fx.shadow_noise_amount = 0.0;
    recipe
}

fn assert_same(a: &ImageBuf, b: &ImageBuf, context: &str) {
    assert_eq!(a.width, b.width, "{context}: width");
    assert_eq!(a.height, b.height, "{context}: height");
    assert_eq!(a.data.len(), b.data.len(), "{context}: data length");
    for (i, (x, y)) in a.data.iter().zip(b.data.iter()).enumerate() {
        let xv = to_f64(*x);
        let yv = to_f64(*y);
        assert!(
            xv == yv || (xv - yv).abs() <= 1e-15,
            "{context}: mismatch at sample {i}: fresh={xv} cached={yv}"
        );
    }
}

#[test]
fn prepared_pipeline_matches_fresh_gpu_render() {
    let engine = StudioEngine::new(data_dir()).expect("init engine");
    if !engine.has_gpu() {
        eprintln!("skipping GPU parity test: no non-CPU backend available");
        return;
    }
    let store = UserStore::new(temp_store_dir("gpu"));
    let input = synthetic_input(48, 32);
    let mut prepared = engine.prepare_render();
    let mut recipe = base_recipe();
    recipe.export.backend = ExportBackend::GpuF32;
    recipe.runtime.film_render.grain.seed = 19;

    let fresh = engine
        .render_image(&input, &recipe, &store, None, Some(ExportBackend::GpuF32))
        .expect("fresh GPU render")
        .linear_rec2020;
    let cached = prepared
        .render_image(
            &input,
            &recipe,
            &store,
            None,
            Some(ExportBackend::GpuF32),
            None,
            None,
        )
        .expect("cached GPU render")
        .expect("not cancelled")
        .linear_rec2020;
    assert_eq!(fresh.width, cached.width);
    assert_eq!(fresh.height, cached.height);
    let max_diff = fresh
        .data
        .iter()
        .zip(cached.data.iter())
        .map(|(a, b)| (to_f64(*a) - to_f64(*b)).abs())
        .fold(0.0_f64, f64::max);
    assert!(max_diff <= 1e-6, "GPU fresh vs cached mismatch: {max_diff}");

    let _ = std::fs::remove_dir_all(store.root());
}

#[test]
fn prepared_pipeline_matches_fresh_render_for_grain_modes_and_seeds() {
    let engine = StudioEngine::new_cpu_only(data_dir()).expect("init CPU engine");
    let store = UserStore::new(temp_store_dir("grain"));
    let input = synthetic_input(48, 32);
    let mut prepared = engine.prepare_render();

    for color_sat in [1.0_f32, 0.5, 0.0] {
        let mut recipe = base_recipe();
        recipe.grain_style.color_saturation = color_sat;
        for seed in [11_u32, 29_u32] {
            recipe.runtime.film_render.grain.seed = seed;
            let fresh = engine
                .render_image(&input, &recipe, &store, None, Some(ExportBackend::CpuF64))
                .expect("fresh render")
                .linear_rec2020;
            let cached = prepared
                .render_image(
                    &input,
                    &recipe,
                    &store,
                    None,
                    Some(ExportBackend::CpuF64),
                    None,
                    None,
                )
                .expect("cached render")
                .expect("not cancelled")
                .linear_rec2020;
            assert_same(
                &fresh,
                &cached,
                &format!("color_saturation={color_sat}, seed={seed}"),
            );
        }
    }

    let _ = std::fs::remove_dir_all(store.root());
}

#[test]
fn prepared_pipeline_matches_locked_ae_and_rebuilds_on_calibration_change() {
    let engine = StudioEngine::new_cpu_only(data_dir()).expect("init CPU engine");
    let store = UserStore::new(temp_store_dir("locked"));
    let input = synthetic_input(48, 32);
    let mut prepared = engine.prepare_render();

    let mut recipe = base_recipe();
    recipe.runtime.camera.auto_exposure = true;
    recipe.runtime.film_render.grain.seed = 7;
    let fresh = engine
        .render_image_with_locked_ae(
            &input,
            &recipe,
            &store,
            None,
            Some(ExportBackend::CpuF64),
            -0.75,
            None,
        )
        .expect("fresh locked-AE render")
        .expect("not cancelled")
        .linear_rec2020;
    let cached = prepared
        .render_image(
            &input,
            &recipe,
            &store,
            None,
            Some(ExportBackend::CpuF64),
            Some(-0.75),
            None,
        )
        .expect("cached locked-AE render")
        .expect("not cancelled")
        .linear_rec2020;
    assert_same(&fresh, &cached, "locked AE");

    // `camera.exposure_compensation_ev` participates in print-exposure
    // calibration, so a changed recipe must not silently reuse the old build.
    recipe.runtime.camera.auto_exposure = false;
    recipe.runtime.camera.exposure_compensation_ev = 0.75;
    recipe.runtime.film_render.grain.seed = 13;
    let fresh = engine
        .render_image(&input, &recipe, &store, None, Some(ExportBackend::CpuF64))
        .expect("fresh render after parameter change")
        .linear_rec2020;
    let cached = prepared
        .render_image(
            &input,
            &recipe,
            &store,
            None,
            Some(ExportBackend::CpuF64),
            None,
            None,
        )
        .expect("cached render after parameter change")
        .expect("not cancelled")
        .linear_rec2020;
    assert_same(&fresh, &cached, "calibration parameter change");

    let _ = std::fs::remove_dir_all(store.root());
}

#[test]
fn prepared_pipeline_matches_fresh_render_with_user_lut() {
    let engine = StudioEngine::new_cpu_only(data_dir()).expect("init CPU engine");
    let store = UserStore::new(temp_store_dir("lut"));
    std::fs::create_dir_all(store.luts_dir()).unwrap();
    std::fs::write(
        store.luts_dir().join("parity-identity.cube"),
        "TITLE \"Identity\"\nLUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n",
    )
    .unwrap();
    let input = synthetic_input(48, 32);
    let mut prepared = engine.prepare_render();

    let mut recipe = base_recipe();
    recipe.mode = WorkflowMode::SpektrafilmPlusLut;
    recipe.lut.lut_id = Some("parity-identity".to_string());
    recipe.lut.placement = LutPlacement::PostFilm;
    recipe.lut.strength = 0.8;
    recipe.runtime.film_render.grain.seed = 5;

    for seed in [5_u32, 17_u32] {
        recipe.runtime.film_render.grain.seed = seed;
        let fresh = engine
            .render_image(&input, &recipe, &store, None, Some(ExportBackend::CpuF64))
            .expect("fresh LUT render")
            .linear_rec2020;
        let cached = prepared
            .render_image(
                &input,
                &recipe,
                &store,
                None,
                Some(ExportBackend::CpuF64),
                None,
                None,
            )
            .expect("cached LUT render")
            .expect("not cancelled")
            .linear_rec2020;
        assert_same(&fresh, &cached, &format!("user LUT seed={seed}"));
    }

    let _ = std::fs::remove_dir_all(store.root());
}

fn assert_gpu_close(a: &ImageBuf, b: &ImageBuf, context: &str) {
    assert_eq!(a.width, b.width, "{context}: width");
    assert_eq!(a.height, b.height, "{context}: height");
    assert_eq!(a.data.len(), b.data.len(), "{context}: data length");
    let max_diff = a
        .data
        .iter()
        .zip(b.data.iter())
        .map(|(x, y)| (to_f64(*x) - to_f64(*y)).abs())
        .fold(0.0_f64, f64::max);
    assert!(
        max_diff <= 1e-6,
        "{context}: GPU cached vs fresh mismatch {max_diff}"
    );
}

#[test]
fn prepared_gpu_resident_cache_tracks_seed_resolution_and_look_changes() {
    let engine = StudioEngine::new(data_dir()).expect("init engine");
    if !engine.has_gpu() {
        eprintln!("skipping GPU resident-cache test: no non-CPU backend available");
        return;
    }
    let store = UserStore::new(temp_store_dir("gpu-resident-cache"));
    let input = synthetic_input(48, 32);
    let input_small = synthetic_input(32, 24);
    let mut prepared = engine.prepare_render();
    let mut recipe = base_recipe();
    recipe.export.backend = ExportBackend::GpuF32;

    // Same resolution, advancing grain seed: the prepared resident chain is
    // reused and the seed is applied per frame.
    for seed in [11_u32, 29_u32, 43_u32] {
        recipe.runtime.film_render.grain.seed = seed;
        let fresh = engine
            .render_image(&input, &recipe, &store, None, Some(ExportBackend::GpuF32))
            .expect("fresh GPU render")
            .linear_rec2020;
        let cached = prepared
            .render_image(
                &input,
                &recipe,
                &store,
                None,
                Some(ExportBackend::GpuF32),
                None,
                None,
            )
            .expect("cached GPU render")
            .expect("not cancelled")
            .linear_rec2020;
        assert_gpu_close(&fresh, &cached, &format!("same size seed={seed}"));
    }

    // Resolution change rebuilds the resolution-keyed resident chain.
    recipe.runtime.film_render.grain.seed = 7;
    let fresh_small = engine
        .render_image(
            &input_small,
            &recipe,
            &store,
            None,
            Some(ExportBackend::GpuF32),
        )
        .expect("fresh GPU render small")
        .linear_rec2020;
    let cached_small = prepared
        .render_image(
            &input_small,
            &recipe,
            &store,
            None,
            Some(ExportBackend::GpuF32),
            None,
            None,
        )
        .expect("cached GPU render small")
        .expect("not cancelled")
        .linear_rec2020;
    assert_gpu_close(&fresh_small, &cached_small, "smaller resolution");

    let fresh_large = engine
        .render_image(&input, &recipe, &store, None, Some(ExportBackend::GpuF32))
        .expect("fresh GPU render large")
        .linear_rec2020;
    let cached_large = prepared
        .render_image(
            &input,
            &recipe,
            &store,
            None,
            Some(ExportBackend::GpuF32),
            None,
            None,
        )
        .expect("cached GPU render large")
        .expect("not cancelled")
        .linear_rec2020;
    assert_gpu_close(&fresh_large, &cached_large, "resolution restored");

    // A look parameter change must rebuild both the calibrated pipeline and
    // its derived resident chain instead of reusing stale tables.
    recipe.runtime.scanner.unsharp_mask = [1.5, 0.6];
    for seed in [5_u32, 19_u32] {
        recipe.runtime.film_render.grain.seed = seed;
        let fresh = engine
            .render_image(&input, &recipe, &store, None, Some(ExportBackend::GpuF32))
            .expect("fresh GPU render unsharp")
            .linear_rec2020;
        let cached = prepared
            .render_image(
                &input,
                &recipe,
                &store,
                None,
                Some(ExportBackend::GpuF32),
                None,
                None,
            )
            .expect("cached GPU render unsharp")
            .expect("not cancelled")
            .linear_rec2020;
        assert_gpu_close(&fresh, &cached, &format!("unsharp seed={seed}"));
    }

    let _ = std::fs::remove_dir_all(store.root());
}
