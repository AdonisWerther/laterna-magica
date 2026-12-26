use std::path::PathBuf;

use spektrafilm_lut::{Lut3D, LutColorSpace};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};
use spektrafilm_studio::{
    BokehStyle, ExportBackend, LightLeakEdge, StudioEngine, StudioRecipe, UserStore, WorkflowMode,
    render_image_tiled_with_depth,
};

fn repo_data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("data")
}

fn synthetic_scene(w: u32, h: u32) -> ImageBuf {
    let mut img = ImageBuf::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let u = x as f64 / w as f64;
            let v = y as f64 / h as f64;
            let mut r = 0.08 + 0.35 * u;
            let mut g = 0.10 + 0.25 * v;
            let mut b = 0.12 + 0.20 * (1.0 - u);
            // Bright specular highlight dots near corners and edges
            if (x == 24 && y == 24) || (x == w - 24 && y == h - 24) {
                r = 1.6;
                g = 1.5;
                b = 1.4;
            }
            img.set(x, y, [from_f64(r), from_f64(g), from_f64(b)]);
        }
    }
    img
}

#[test]
fn test_full_frame_vs_tiled_parity_with_all_v03_fx_and_auto_exposure() {
    let engine = StudioEngine::new(repo_data_dir()).expect("engine");
    let tmp = std::env::temp_dir().join(format!("sf_v03_tile_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let store = UserStore::new(&tmp);

    let img = synthetic_scene(160, 120);
    let mut recipe = StudioRecipe::default();
    recipe.film_profile = "kodak_portra_400".into();
    recipe.runtime.camera.auto_exposure = true;
    recipe.runtime.film_render.grain.active = false;
    recipe.runtime.film_render.halation.active = false;
    recipe.runtime.film_render.glare.active = false;
    recipe.runtime.print_render.glare.active = false;
    recipe.runtime.scanner.unsharp_mask = [0.0, 0.0];

    // Enable ALL 3 new v0.3 stages simultaneously
    recipe.vintage_bokeh.active = true;
    recipe.vintage_bokeh.style = BokehStyle::HeliosSwirl;
    recipe.vintage_bokeh.blur_strength = 0.025;
    recipe.vintage_bokeh.swirl_amount = 0.85;

    recipe.chromatic_aberration.active = true;
    recipe.chromatic_aberration.lateral_strength = 0.6;
    recipe.chromatic_aberration.axial_strength = 0.4;

    recipe.analog_defects.light_leaks.active = true;
    recipe.analog_defects.light_leaks.edge = LightLeakEdge::Right;
    recipe.analog_defects.light_leaks.intensity = 0.85;

    recipe.analog_defects.scratches.active = true;
    recipe.analog_defects.scratches.scratch_density = 0.6;
    recipe.analog_defects.scratches.dust_density = 0.5;
    recipe.analog_defects.scratches.hair_fibers = 0.4;

    let full = engine
        .render_image_with_context(
            &img,
            &recipe,
            &store,
            None,
            Some(ExportBackend::CpuF64),
            None,
            None,
        )
        .expect("full render");

    let tiled = render_image_tiled_with_depth(
        &engine,
        &img,
        &recipe,
        &store,
        64,
        32,
        Some(ExportBackend::CpuF64),
        None,
        None,
        None,
    )
    .expect("tiled render");

    assert_eq!(full.linear_rec2020.width, tiled.linear_rec2020.width);
    assert_eq!(full.linear_rec2020.height, tiled.linear_rec2020.height);

    let mut max_diff = 0.0_f64;
    for (a, b) in full
        .linear_rec2020
        .data
        .iter()
        .zip(tiled.linear_rec2020.data.iter())
    {
        max_diff = max_diff.max((to_f64(*a) - to_f64(*b)).abs());
    }
    assert!(
        max_diff < 2e-3,
        "full-frame vs tiled mismatch with all v0.3 FX + AE active: max_abs_diff = {max_diff:.6}"
    );

    // Also verify light leak authentically brightened the right side even with auto_exposure=true
    let mut no_leak = recipe.clone();
    no_leak.analog_defects.light_leaks.active = false;
    let base = engine
        .render_image_with_context(
            &img,
            &no_leak,
            &store,
            None,
            Some(ExportBackend::CpuF64),
            None,
            None,
        )
        .expect("no-leak render");
    let mut leak_right_r = 0.0_f64;
    let mut base_right_r = 0.0_f64;
    for y in 20..100 {
        leak_right_r += to_f64(full.linear_rec2020.get(155, y)[0]);
        base_right_r += to_f64(base.linear_rec2020.get(155, y)[0]);
    }
    assert!(
        leak_right_r > base_right_r * 1.05,
        "pre-film light leak should brighten right edge under AE ({leak_right_r:.3} vs {base_right_r:.3})"
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_lumix_lut_bake_strips_all_v03_spatial_fx() {
    let engine = StudioEngine::new(repo_data_dir()).expect("engine");
    let tmp = std::env::temp_dir().join(format!("sf_v03_lut_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let store = UserStore::new(&tmp);

    let clean_recipe = StudioRecipe::default();
    let mut fx_recipe = clean_recipe.clone();
    fx_recipe.vintage_bokeh.active = true;
    fx_recipe.vintage_bokeh.blur_strength = 0.03;
    fx_recipe.chromatic_aberration.active = true;
    fx_recipe.chromatic_aberration.lateral_strength = 0.9;
    fx_recipe.chromatic_aberration.axial_strength = 0.8;
    fx_recipe.analog_defects.light_leaks.active = true;
    fx_recipe.analog_defects.light_leaks.intensity = 1.5;
    fx_recipe.analog_defects.scratches.active = true;
    fx_recipe.analog_defects.scratches.scratch_density = 0.9;

    let path_clean = tmp.join("clean.cube");
    let path_fx = tmp.join("fx.cube");
    engine
        .bake_lumix_lut(&clean_recipe, &store, LutColorSpace::Srgb, 9, &path_clean)
        .expect("bake clean");
    engine
        .bake_lumix_lut(&fx_recipe, &store, LutColorSpace::Srgb, 9, &path_fx)
        .expect("bake fx");

    let lut_a = Lut3D::from_file(&path_clean).unwrap();
    let lut_b = Lut3D::from_file(&path_fx).unwrap();
    let mut max_diff = 0.0_f32;
    for (a, b) in lut_a.table.iter().zip(lut_b.table.iter()) {
        for c in 0..3 {
            max_diff = max_diff.max((a[c] - b[c]).abs());
        }
    }
    assert!(
        max_diff < 1e-5,
        "LUT bake must strip all spatial v0.3 FX; got max_diff={max_diff}"
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_mode3_lut_plus_analog_optics_applies_v03_fx() {
    let engine = StudioEngine::new(repo_data_dir()).expect("engine");
    let tmp = std::env::temp_dir().join(format!("sf_v03_m3_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let store = UserStore::new(&tmp);

    let img = synthetic_scene(64, 48);
    let mut recipe = StudioRecipe::default();
    recipe.mode = WorkflowMode::LutPlusAnalogOptics;
    recipe.runtime.film_render.grain.active = false;
    recipe.runtime.film_render.halation.active = false;

    let clean = engine
        .render_image(&img, &recipe, &store, None, Some(ExportBackend::CpuF64))
        .unwrap();

    recipe.vintage_bokeh.active = true;
    recipe.chromatic_aberration.active = true;
    recipe.analog_defects.light_leaks.active = true;
    recipe.analog_defects.scratches.active = true;
    let fx = engine
        .render_image(&img, &recipe, &store, None, Some(ExportBackend::CpuF64))
        .unwrap();

    let diff: f64 = clean
        .linear_rec2020
        .data
        .iter()
        .zip(fx.linear_rec2020.data.iter())
        .map(|(a, b)| (to_f64(*a) - to_f64(*b)).abs())
        .sum();
    assert!(diff > 1.0, "Mode 3 should visibly apply v0.3 effects, diff={diff}");
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_auto_exposure_not_cancelled_when_pre_film_bokeh_enabled() {
    let engine = StudioEngine::new(repo_data_dir()).expect("engine");
    let tmp = std::env::temp_dir().join(format!("sf_v03_ae_fix_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let store = UserStore::new(&tmp);

    // Dark uniform scene (linear 0.025 -> ~3 stops below 0.184 mid-grey) where AE lifts exposure strongly
    let mut img = ImageBuf::new(64, 48);
    for px in img.pixels_mut() {
        px[0] = from_f64(0.020);
        px[1] = from_f64(0.032);
        px[2] = from_f64(0.022);
    }

    let mut base_recipe = StudioRecipe::default();
    base_recipe.film_profile = "kodak_portra_400".into();
    base_recipe.runtime.camera.auto_exposure = true;
    base_recipe.runtime.film_render.grain.active = false;
    base_recipe.runtime.film_render.halation.active = false;
    base_recipe.runtime.film_render.glare.active = false;
    base_recipe.runtime.print_render.glare.active = false;
    base_recipe.runtime.scanner.unsharp_mask = [0.0, 0.0];
    base_recipe.vintage_bokeh.active = false;

    let mut bokeh_zero_recipe = base_recipe.clone();
    bokeh_zero_recipe.vintage_bokeh.active = true;
    bokeh_zero_recipe.vintage_bokeh.blur_strength = 0.0;
    bokeh_zero_recipe.vintage_bokeh.optical_vignette = 0.0;

    let off = engine
        .render_image_with_context(&img, &base_recipe, &store, None, Some(ExportBackend::CpuF64), None, None)
        .expect("off render");
    let on = engine
        .render_image_with_context(&img, &bokeh_zero_recipe, &store, None, Some(ExportBackend::CpuF64), None, None)
        .expect("on render");

    let mean_off = off.linear_rec2020.data.iter().map(|v| to_f64(*v)).sum::<f64>()
        / off.linear_rec2020.data.len() as f64;
    let mean_on = on.linear_rec2020.data.iter().map(|v| to_f64(*v)).sum::<f64>()
        / on.linear_rec2020.data.len() as f64;

    assert!(
        (mean_off - mean_on).abs() < 5e-3,
        "enabling pre-film bokeh must not break auto-exposure via enlarger compensation (off={mean_off:.4}, on={mean_on:.4})"
    );
    let _ = std::fs::remove_dir_all(&tmp);
}
