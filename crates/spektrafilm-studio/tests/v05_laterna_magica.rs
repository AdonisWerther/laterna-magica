use std::path::PathBuf;

use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};
use spektrafilm_studio::{
    ExportBackend, StudioEngine, StudioRecipe, UserStore, apply_stock_physical_defaults,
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
    let p = std::env::temp_dir().join(format!("laterna_v05_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    UserStore::new(&p)
}

/// 4-quadrant 16x16 synthetic test image (linear ITU-R BT.2020):
/// - TL (0..8, 0..8): dark neutral gray (0.04)
/// - TR (8..16, 0..8): bright neutral gray (0.72)
/// - BL (0..8, 8..16): saturated red (0.75, 0.04, 0.04)
/// - BR (8..16, 8..16): saturated blue (0.04, 0.04, 0.75)
fn four_patch_image() -> ImageBuf {
    let (w, h) = (16u32, 16u32);
    let mut img = ImageBuf::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let rgb = match (x >= 8, y >= 8) {
                (false, false) => [0.04, 0.04, 0.04],
                (true, false) => [0.72, 0.72, 0.72],
                (false, true) => [0.75, 0.04, 0.04],
                (true, true) => [0.04, 0.04, 0.75],
            };
            let i = ((y * w + x) * 3) as usize;
            img.data[i] = from_f64(rgb[0]);
            img.data[i + 1] = from_f64(rgb[1]);
            img.data[i + 2] = from_f64(rgb[2]);
        }
    }
    img
}

fn luma(px: [f64; 3]) -> f64 {
    0.2627 * px[0] + 0.6780 * px[1] + 0.0593 * px[2]
}

#[test]
fn test_all_75_films_positive_luminance_and_color_channel_fidelity() {
    let engine = StudioEngine::new(data_dir()).unwrap();
    let store = temp_store("all_75_films");
    let films = engine.list_film_profile_summaries(None).unwrap();
    assert_eq!(films.len(), 75, "expected 75 film profiles");

    let img = four_patch_image();
    // Creative false-color / IR stocks intentionally remap color channels
    let false_color_stocks = [
        "kodak_aerochrome_1443",
        "fotufilm_infrared_color",
        "lomography_lomochrome_turquoise",
        "lomography_lomochrome_metropolis",
    ];

    for summary in &films {
        let mut recipe = StudioRecipe::default();
        apply_stock_physical_defaults(&mut recipe, summary);
        recipe.runtime.camera.auto_exposure = false;
        recipe.runtime.film_render.grain.active = false;
        recipe.runtime.film_render.halation.active = false;

        let out = engine
            .render_image(&img, &recipe, &store, None, Some(ExportBackend::CpuF64))
            .unwrap_or_else(|e| panic!("film '{}' failed to render: {e:#}", summary.id));

        let px = |x: u32, y: u32| -> [f64; 3] {
            let p = out.linear_rec2020.get(x, y);
            [to_f64(p[0]), to_f64(p[1]), to_f64(p[2])]
        };
        let dark = px(4, 4);
        let bright = px(12, 4);
        let red = px(4, 12);
        let blue = px(12, 12);

        for (name, p) in [("dark", dark), ("bright", bright), ("red", red), ("blue", blue)] {
            for c in 0..3 {
                assert!(
                    p[c].is_finite(),
                    "film '{}' produced non-finite pixel on {name}[{c}] = {}",
                    summary.id,
                    p[c]
                );
            }
        }

        // Every film (slide positive AND printed negative) must produce positive luminance ordering!
        assert!(
            luma(bright) > luma(dark) + 0.05,
            "film '{}' ({}) appears inverted or flat! dark={dark:?} (Y={:.4}), bright={bright:?} (Y={:.4})",
            summary.id,
            summary.film_type,
            luma(dark),
            luma(bright)
        );

        // Standard color stocks must preserve primary red vs blue hue polarity (no null->1.0 swap!)
        if !summary.is_bw && !false_color_stocks.contains(&summary.id.as_str()) {
            assert!(
                red[0] > red[2] * 1.15,
                "film '{}' swapped/inverted RED patch! red={red:?}",
                summary.id
            );
            assert!(
                blue[2] > blue[0] * 1.15,
                "film '{}' swapped/inverted BLUE patch! blue={blue:?}",
                summary.id
            );
        }
    }
}


#[test]
fn test_defect_seed_auto_randomization_presets_and_batch_determinism() {
    use spektrafilm_studio::{
        derive_batch_seed, fresh_random_seed, light_leak_presets, scratch_presets,
    };

    // Rapid consecutive seeds must be non-zero and distinct
    let s1 = fresh_random_seed();
    let s2 = fresh_random_seed();
    let s3 = fresh_random_seed();
    assert_ne!(s1, 0);
    assert_ne!(s1, s2);
    assert_ne!(s2, s3);

    // Legacy v1 recipe JSON without `auto_randomize_seed` defaults to `true`
    let old = StudioRecipe::from_json_str(r#"{"schema_version":1}"#).unwrap();
    assert!(old.analog_defects.scratches.auto_randomize_seed);
    assert!(old.analog_defects.light_leaks.auto_randomize_seed);

    // Applying the same ScratchPreset to two separate recipes yields different seeds when auto_randomize_seed=true
    let preset = scratch_presets()
        .into_iter()
        .find(|p| p.id == "projector_8mm")
        .unwrap();
    let mut r_a = StudioRecipe::neutral_original();
    let mut r_b = StudioRecipe::neutral_original();
    preset.apply_to_recipe(&mut r_a);
    preset.apply_to_recipe(&mut r_b);
    assert_ne!(
        r_a.analog_defects.scratches.seed, r_b.analog_defects.scratches.seed,
        "two photos applying the same scratch preset must not share identical scratch seeds"
    );

    // Seed-lock (`auto_randomize_seed = false`) preserves explicit seed across preset application & randomize_defect_seeds
    let mut locked = StudioRecipe::neutral_original();
    locked.analog_defects.scratches.auto_randomize_seed = false;
    locked.analog_defects.scratches.seed = 77777;
    locked.analog_defects.light_leaks.auto_randomize_seed = false;
    locked.analog_defects.light_leaks.seed = 88888;
    preset.apply_to_recipe(&mut locked);
    assert!(!locked.analog_defects.scratches.auto_randomize_seed);
    assert_eq!(locked.analog_defects.scratches.seed, 77777);
    let leak_preset = light_leak_presets()
        .into_iter()
        .find(|p| p.id == "hinge_left")
        .unwrap();
    leak_preset.apply_to_recipe(&mut locked);
    assert!(!locked.analog_defects.light_leaks.auto_randomize_seed);
    assert_eq!(locked.analog_defects.light_leaks.seed, 88888);
    locked.randomize_defect_seeds();
    assert_eq!(locked.analog_defects.scratches.seed, 77777);
    assert_eq!(locked.analog_defects.light_leaks.seed, 88888);

    // Batch per-file seed derivation: unique per file name, deterministic on repeat, untouched when locked
    let base = r_a.clone();
    let b1 = base.with_batch_file_seed("IMG_0001.JPG");
    let b2 = base.with_batch_file_seed("IMG_0002.JPG");
    let b1_repeat = base.with_batch_file_seed("IMG_0001.JPG");
    assert_ne!(b1.analog_defects.scratches.seed, b2.analog_defects.scratches.seed);
    assert_eq!(b1.analog_defects.scratches.seed, b1_repeat.analog_defects.scratches.seed);
    assert_ne!(derive_batch_seed(42, "a.jpg"), derive_batch_seed(42, "b.jpg"));

    let locked_batch = locked.with_batch_file_seed("IMG_0002.JPG");
    assert_eq!(locked_batch.analog_defects.scratches.seed, 77777);

    // Visually verify two recipes rendered with r_a vs r_b actually produce different scratch pixels!
    let engine = StudioEngine::new(data_dir()).unwrap();
    let store = temp_store("defect_rand");
    let img = ImageBuf::from_data(96, 96, vec![from_f64(0.35); 96 * 96 * 3]);
    let out_a = engine
        .render_image(&img, &r_a, &store, None, Some(ExportBackend::CpuF64))
        .unwrap();
    let out_b = engine
        .render_image(&img, &r_b, &store, None, Some(ExportBackend::CpuF64))
        .unwrap();
    let diff_sum: f64 = out_a
        .linear_rec2020
        .data
        .iter()
        .zip(out_b.linear_rec2020.data.iter())
        .map(|(a, b)| (to_f64(*a) - to_f64(*b)).abs())
        .sum();
    assert!(
        diff_sum > 1.0,
        "expected randomized scratch seeds to render visibly distinct defect patterns (diff_sum={diff_sum})"
    );
}
