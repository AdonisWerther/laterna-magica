use std::path::PathBuf;

use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};
use spektrafilm_studio::{
    ExportBackend, StudioEngine, StudioRecipe, UserStore, apply_stock_physical_defaults,
    halation_presets, render_image_tiled, stock_rms_granularity,
};

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("data")
}

fn temp_store(name: &str) -> UserStore {
    let p = std::env::temp_dir().join(format!("spektrafilm_v04_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    UserStore::new(&p)
}

#[test]
fn test_all_90_profiles_load_and_key_new_stocks_render_cleanly() {
    let engine = StudioEngine::new(data_dir()).unwrap();
    let store = temp_store("stocks90");

    let films = engine.list_film_profile_summaries(None).unwrap();
    let prints = engine.list_print_profile_summaries(None).unwrap();
    assert_eq!(
        films.len() + prints.len(),
        90,
        "expected 90 total profiles (films={}, prints={})",
        films.len(),
        prints.len()
    );

    let approx_count = films.iter().filter(|f| f.is_approximate).count();
    assert_eq!(approx_count, 9, "expected exactly 9 [APPROX] sample-modeled stocks");

    // Verify new illuminants (T, BB3200, BB3100, K75P), B&W families, slides, and prints render without NaN
    let img = ImageBuf::from_data(32, 32, vec![from_f64(0.184); 32 * 32 * 3]);
    for stock_id in [
        "ilford_hp5_plus",
        "fujifilm_acros_100_ii",
        "fujifilm_velvia_50",
        "fujifilm_eterna_250d",
        "kodak_exr_100t",
        "kodak_portra_400nc",
        "agfa_portrait_xps_160",
        "cinestill_800t",
    ] {
        let summary = films
            .iter()
            .find(|f| f.id == stock_id)
            .unwrap_or_else(|| panic!("missing film stock {stock_id}"));
        let mut recipe = StudioRecipe::default();
        apply_stock_physical_defaults(&mut recipe, summary);
        recipe.runtime.film_render.grain.active = false;
        let out = engine
            .render_image(&img, &recipe, &store, None, Some(ExportBackend::CpuF64))
            .unwrap();
        let px = out.linear_rec2020.get(16, 16);
        for c in 0..3 {
            let v = to_f64(px[c]);
            assert!(v.is_finite() && v > 0.01 && v < 0.99, "{stock_id} ch {c} = {v}");
        }
    }

    assert!(stock_rms_granularity("kodak_portra_400").is_some());
    assert!(stock_rms_granularity("ilford_hp5_plus").is_some());
    assert!(stock_rms_granularity("kodak_exr_100t").is_some());
}

#[test]
fn test_halation_presets_produce_visible_red_halo_on_sdr_highlights_gpu_and_cpu() {
    let engine = StudioEngine::new(data_dir()).unwrap();
    let store = temp_store("halation_sdr");

    // 160x120 dark scene with a pure-white SDR lamp (linear 1.0) in the center
    let (w, h) = (160u32, 120u32);
    let mut img = ImageBuf::from_data(w, h, vec![from_f64(0.005); (w * h * 3) as usize]);
    for y in 40..80 {
        for x in 60..100 {
            let i = ((y * w + x) * 3) as usize;
            img.data[i] = from_f64(1.0);
            img.data[i + 1] = from_f64(1.0);
            img.data[i + 2] = from_f64(1.0);
        }
    }

    let presets = halation_presets();
    assert_eq!(presets.len(), 5);
    let off = presets.iter().find(|p| p.id == "off").unwrap();
    let cinestill = presets.iter().find(|p| p.id == "cinestill").unwrap();

    for backend in [ExportBackend::CpuF64, ExportBackend::GpuF32] {
        let mut r_off = StudioRecipe::default();
        r_off.runtime.camera.auto_exposure = false;
        r_off.runtime.camera.film_format_mm = 36.0;
        r_off.runtime.film_render.grain.active = false;
        off.apply_to_recipe(&mut r_off);

        let mut r_cine = r_off.clone();
        cinestill.apply_to_recipe(&mut r_cine);

        let out_off = engine.render_image(&img, &r_off, &store, None, Some(backend)).unwrap();
        let out_cine = engine.render_image(&img, &r_cine, &store, None, Some(backend)).unwrap();

        // Sample 2 px outside the bright lamp box (x=58, y=60 — ~1.25% of frame width)
        let p_off = out_off.linear_rec2020.get(58, 60);
        let p_cine = out_cine.linear_rec2020.get(58, 60);
        let red_gain = to_f64(p_cine[0]) - to_f64(p_off[0]);
        let red_over_blue = to_f64(p_cine[0]) - to_f64(p_cine[2]);
        assert!(
            red_gain > 0.05 && red_over_blue > 0.04,
            "backend={backend:?}: expected unmistakable red halation halo on SDR lamp, got off={:?} cine={:?}",
            p_off,
            p_cine
        );
    }
}

#[test]
fn test_neutral_original_is_bit_identical_passthrough_and_v1_json_backwards_compat() {
    let engine = StudioEngine::new(data_dir()).unwrap();
    let store = temp_store("neutral_orig");

    let mut img = ImageBuf::new(64, 48);
    for y in 0..48 {
        for x in 0..64 {
            let i = ((y * 64 + x) * 3) as usize;
            img.data[i] = from_f64((x as f64 / 63.0) * 0.8 + 0.05);
            img.data[i + 1] = from_f64((y as f64 / 47.0) * 0.7 + 0.1);
            img.data[i + 2] = from_f64(0.3);
        }
    }

    let neutral = StudioRecipe::neutral_original();
    assert!(!neutral.film_active);
    assert!(neutral.is_pure_passthrough());

    let out = engine
        .render_image(&img, &neutral, &store, None, Some(ExportBackend::GpuF32))
        .unwrap();
    assert_eq!(out.backend_used, "original");
    for (a, b) in img.data.iter().zip(out.linear_rec2020.data.iter()) {
        assert!((to_f64(*a) - to_f64(*b)).abs() < 1e-6);
    }

    let tiled_out = render_image_tiled(
        &engine,
        &img,
        &neutral,
        &store,
        32,
        8,
        Some(ExportBackend::CpuF64),
        None,
        None,
    )
    .unwrap();
    for (a, b) in img.data.iter().zip(tiled_out.linear_rec2020.data.iter()) {
        assert!((to_f64(*a) - to_f64(*b)).abs() < 1e-6);
    }

    // Old v1 recipe JSON without `film_active` must deserialize with `film_active == true`
    let old_json = r#"{"schema_version":1,"film_profile":"kodak_portra_400"}"#;
    let parsed = StudioRecipe::from_json_str(old_json).unwrap();
    assert!(parsed.film_active);
}

#[test]
fn test_8mm_format_produces_organic_emulsion_softness_vs_35mm() {
    let engine = StudioEngine::new(data_dir()).unwrap();
    let store = temp_store("format_8mm");

    // 640x120 step edge (realistic film-resolving pitch: 8mm -> 7.5 um/px, 35mm -> 56.25 um/px)
    let (w, h) = (640u32, 120u32);
    let mut img = ImageBuf::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let v = if x < w / 2 { 0.08 } else { 0.65 };
            let i = ((y * w + x) * 3) as usize;
            img.data[i] = from_f64(v);
            img.data[i + 1] = from_f64(v);
            img.data[i + 2] = from_f64(v);
        }
    }

    let mut r35 = StudioRecipe::default();
    r35.runtime.camera.auto_exposure = false;
    r35.runtime.camera.film_format_mm = 36.0;
    r35.runtime.camera.lens_blur_um = 0.0;
    r35.runtime.film_render.grain.sublayers_active = true;
    r35.runtime.film_render.grain.n_sub_layers = 3;
    r35.runtime.film_render.grain.blur_dye_clouds_um = 1.6;
    r35.runtime.film_render.grain.mult_usm = [0.65, 0.75];

    let mut r8 = r35.clone();
    r8.runtime.camera.film_format_mm = 4.8; // Regular 8mm
    r8.runtime.camera.lens_blur_um = 5.5;
    r8.runtime.scanner.unsharp_mask = [0.55, 0.25];

    let out35 = engine
        .render_image(&img, &r35, &store, None, Some(ExportBackend::GpuF32))
        .unwrap();
    let out8 = engine
        .render_image(&img, &r8, &store, None, Some(ExportBackend::GpuF32))
        .unwrap();

    // Average horizontal edge jump across the center boundary (x = 319 -> 320)
    let edge_slope = |buf: &ImageBuf| -> f64 {
        let mut s = 0.0;
        for y in 20..100 {
            let l = to_f64(buf.get(319, y)[1]);
            let r = to_f64(buf.get(320, y)[1]);
            s += (r - l).abs();
        }
        s / 80.0
    };
    let slope35 = edge_slope(&out35.linear_rec2020);
    let slope8 = edge_slope(&out8.linear_rec2020);
    assert!(
        slope8 < slope35 * 0.75,
        "expected 8mm emulsion scatter + dye clouds + optical MTF to soften edge organically vs 35mm (slope35={slope35:.4}, slope8={slope8:.4})"
    );
}
