//! Verifies that exposing `GrainParams::seed` actually changes the physical
//! spectral grain on the CPU reference path and stays deterministic.

use std::path::PathBuf;

use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};
use spektrafilm_studio::{ExportBackend, StudioEngine, StudioRecipe, UserStore, WorkingColorSpace};

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("data")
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

#[test]
fn grain_seed_changes_physical_grain_and_is_deterministic() {
    let dir = std::env::temp_dir().join(format!(
        "spektrafilm-grain-seed-test-{}",
        std::process::id()
    ));
    let store = UserStore::new(&dir);
    let engine = StudioEngine::new_cpu_only(data_dir()).expect("init CPU engine");
    let input = synthetic_input(48, 32);

    let mut recipe = StudioRecipe::default();
    recipe.mode = spektrafilm_studio::WorkflowMode::Spektrafilm;
    recipe.film_active = true;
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

    recipe.runtime.film_render.grain.seed = 11;
    let a = engine
        .render_image(&input, &recipe, &store, None, Some(ExportBackend::CpuF64))
        .expect("render seed 11")
        .linear_rec2020;

    recipe.runtime.film_render.grain.seed = 12;
    let b = engine
        .render_image(&input, &recipe, &store, None, Some(ExportBackend::CpuF64))
        .expect("render seed 12")
        .linear_rec2020;

    recipe.runtime.film_render.grain.seed = 11;
    let a2 = engine
        .render_image(&input, &recipe, &store, None, Some(ExportBackend::CpuF64))
        .expect("render seed 11 again")
        .linear_rec2020;

    let mut max_ab = 0.0_f64;
    let mut max_aa = 0.0_f64;
    let mut rms_ab = 0.0_f64;
    for ((x, y), z) in a.data.iter().zip(b.data.iter()).zip(a2.data.iter()) {
        let x = to_f64(*x);
        let y = to_f64(*y);
        let z = to_f64(*z);
        max_ab = max_ab.max((x - y).abs());
        max_aa = max_aa.max((x - z).abs());
        rms_ab += (x - y) * (x - y);
    }
    rms_ab = (rms_ab / a.data.len() as f64).sqrt();

    assert_eq!(max_aa, 0.0, "same seed must reproduce bit-identical grain");
    assert!(
        rms_ab > 1e-4 && max_ab > 1e-3,
        "different grain seeds must change the output (rms={rms_ab}, max={max_ab})"
    );
}
