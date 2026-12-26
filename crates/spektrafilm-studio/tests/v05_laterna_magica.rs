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
