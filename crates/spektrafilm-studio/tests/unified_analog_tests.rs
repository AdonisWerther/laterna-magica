use std::path::PathBuf;

use spektrafilm_lut::LutColorSpace;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};
use spektrafilm_studio::{
    AnalogVideoModel, ExportBackend, LightLeakEdge, LightLeakMotionMode, StudioEngine,
    StudioRecipe, UserStore, render_image_tiled,
};

fn repo_data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("data")
}

fn gradient_image(w: u32, h: u32) -> ImageBuf {
    let mut img = ImageBuf::new(w, h);
    for y in 0..h {
        for x in 0..w {
            img.set(
                x,
                y,
                [
                    from_f64(0.10 + 0.55 * (x as f64 / w.max(1) as f64)),
                    from_f64(0.14 + 0.45 * (y as f64 / h.max(1) as f64)),
                    from_f64(0.18 + 0.30 * ((x + y) as f64 / (w + h).max(1) as f64)),
                ],
            );
        }
    }
    img
}

#[test]
fn still_photo_analog_video_vhs_and_ntsc_render_on_original() {
    let tmp = std::env::temp_dir().join(format!("lm_unified_av_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let store = UserStore::new(&tmp);
    let engine = StudioEngine::new_cpu_only(repo_data_dir()).unwrap();
    let img = gradient_image(64, 48);

    for model in [AnalogVideoModel::NtscRs, AnalogVideoModel::VhsPhys] {
        let mut recipe = StudioRecipe::neutral_original();
        recipe.analog_video.enabled = true;
        recipe.analog_video.model = model;
        recipe.analog_video.crt.enabled = true;
        assert!(!recipe.is_pure_passthrough());

        let res = engine
            .render_image(&img, &recipe, &store, None, Some(ExportBackend::CpuF64))
            .unwrap();
        assert_eq!((res.linear_rec2020.width, res.linear_rec2020.height), (64, 48));
        let diff: f64 = img
            .data
            .iter()
            .zip(res.linear_rec2020.data.iter())
            .map(|(a, b)| (to_f64(*a) - to_f64(*b)).abs())
            .sum();
        assert!(diff > 1.0, "model {model:?} must visibly alter still photo");
    }

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn still_photo_tiled_analog_video_and_lut_bake_isolation() {
    let tmp = std::env::temp_dir().join(format!("lm_unified_tile_lut_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let store = UserStore::new(&tmp);
    let engine = StudioEngine::new_cpu_only(repo_data_dir()).unwrap();
    let img = gradient_image(128, 96);

    let mut recipe = StudioRecipe::neutral_original();
    recipe.analog_video.enabled = true;
    recipe.analog_video.model = AnalogVideoModel::NtscRs;
    recipe.analog_video.tape.enabled = true;
    recipe.analog_video.crt.enabled = true;

    let tiled = render_image_tiled(
        &engine,
        &img,
        &recipe,
        &store,
        64,
        16,
        Some(ExportBackend::CpuF64),
        None,
        None,
    )
    .unwrap();
    assert_eq!((tiled.linear_rec2020.width, tiled.linear_rec2020.height), (128, 96));
    let diff: f64 = img
        .data
        .iter()
        .zip(tiled.linear_rec2020.data.iter())
        .map(|(a, b)| (to_f64(*a) - to_f64(*b)).abs())
        .sum();
    assert!(diff > 1.0, "tiled export must apply analog_video post-stitch");

    // LUT bake must exclude analog_video so identical original recipes bake identically
    let clean = StudioRecipe::neutral_original();
    let lut_clean = tmp.join("clean.cube");
    let lut_vhs = tmp.join("vhs.cube");
    engine
        .bake_lumix_lut(&clean, &store, LutColorSpace::Srgb, 9, &lut_clean)
        .unwrap();
    engine
        .bake_lumix_lut(&recipe, &store, LutColorSpace::Srgb, 9, &lut_vhs)
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(&lut_clean).unwrap(),
        std::fs::read_to_string(&lut_vhs).unwrap(),
        "lut_bake must strip analog_video completely"
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn bw_film_with_dynamic_light_leaks_remains_monochrome() {
    let tmp = std::env::temp_dir().join(format!("lm_unified_bw_leak_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let store = UserStore::new(&tmp);
    let engine = StudioEngine::new_cpu_only(repo_data_dir()).unwrap();
    let img = gradient_image(64, 48);

    let mut recipe = StudioRecipe::default();
    recipe.film_active = true;
    recipe.film_profile = "ilford_hp5_plus".to_string();
    recipe.scan_film = true;
    recipe.runtime.film_render.grain.active = false;
    recipe.runtime.film_render.halation.active = false;
    recipe.analog_defects.light_leaks.active = true;
    recipe.analog_defects.light_leaks.edge = LightLeakEdge::Right;
    recipe.analog_defects.light_leaks.intensity = 1.1;
    recipe.analog_defects.light_leaks.width = 0.45;
    recipe.analog_defects.light_leaks.motion_mode = LightLeakMotionMode::FilmBurnFlash;
    recipe.analog_defects.light_leaks.motion_phase_sec = 0.8;

    let res = engine
        .render_image(&img, &recipe, &store, None, Some(ExportBackend::CpuF64))
        .unwrap();
    for px in res.linear_rec2020.data.chunks_exact(3) {
        let r = to_f64(px[0]);
        let g = to_f64(px[1]);
        let b = to_f64(px[2]);
        assert!(
            (r - g).abs() < 1e-3 && (g - b).abs() < 1e-3,
            "B&W film with pre-film dynamic light leak must stay neutral: ({r}, {g}, {b})"
        );
    }

    let _ = std::fs::remove_dir_all(&tmp);
}
