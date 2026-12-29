//! Cinema workflow checks: bundled cinema negative -> print film path and the
//! opt-in virtual DI direct negative scan.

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

fn synthetic_ramp(w: u32, h: u32) -> ImageBuf {
    let mut img = ImageBuf::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let fx = x as f64 / (w - 1).max(1) as f64;
            let v = 0.02 + 0.78 * fx;
            img.set(x, y, [from_f64(v), from_f64(v), from_f64(v)]);
        }
    }
    img
}

fn base_recipe(film: &str) -> StudioRecipe {
    let mut recipe = StudioRecipe::default();
    recipe.mode = spektrafilm_studio::WorkflowMode::Spektrafilm;
    recipe.film_active = true;
    recipe.film_profile = film.to_string();
    recipe.export.backend = ExportBackend::CpuF64;
    recipe.export.output_color_space = WorkingColorSpace::Srgb;
    recipe.runtime.camera.auto_exposure = false;
    recipe.runtime.camera.exposure_compensation_ev = 0.0;
    recipe.runtime.film_render.grain.active = false;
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

fn luma(px: [f64; 3]) -> f64 {
    0.2627 * px[0] + 0.6780 * px[1] + 0.0593 * px[2]
}

fn quadrant_stats(img: &ImageBuf) -> (f64, f64, f64) {
    let w = img.width;
    let h = img.height;
    let mut dark = 0.0;
    let mut bright = 0.0;
    let mut chroma = 0.0;
    for y in 0..h {
        for x in 0..w {
            let px = img.get(x, y);
            let p = [to_f64(px[0]), to_f64(px[1]), to_f64(px[2])];
            let l = luma(p);
            if x < w / 5 {
                dark += l;
            } else if x >= w * 4 / 5 {
                bright += l;
            } else {
                chroma += (p[0] - p[1]).abs() + (p[1] - p[2]).abs();
            }
        }
    }
    let edge = ((h * (w / 5)) as f64).max(1.0);
    let mid = ((h * (w * 3 / 5)) as f64).max(1.0);
    (dark / edge, bright / edge, chroma / mid)
}

#[test]
fn cinema_negative_print_and_direct_scan_are_positive() {
    let engine = StudioEngine::new_cpu_only(data_dir()).unwrap();
    let store = UserStore::new(
        std::env::temp_dir().join(format!("spektrafilm-cinema-test-{}", std::process::id())),
    );
    let input = synthetic_ramp(64, 32);

    // Print path: Kodak Vision3 250D -> bundled Kodak 2383 cinema print.
    let mut print_recipe = base_recipe("kodak_vision3_250d");
    let print = engine
        .render_image(
            &input,
            &print_recipe,
            &store,
            None,
            Some(ExportBackend::CpuF64),
        )
        .unwrap()
        .linear_rec2020;
    let v3 = spektrafilm_core::profile::load_profile_by_name(&data_dir(), "kodak_vision3_250d")
        .expect("load Vision3 profile");
    assert!(v3.is_cinema());
    assert_eq!(v3.info.target_print.as_deref(), Some("kodak_2383"));
    let (pd, pb, pc) = quadrant_stats(&print);
    assert!(pb > pd + 0.05, "cinema print path must be positive");
    assert!(pc < 0.06, "neutral ramp should stay near-neutral: {pc}");

    // Opt-in virtual DI scanner: direct inverted negative density scan.
    print_recipe.direct_negative_scan = true;
    let direct = engine
        .render_image(
            &input,
            &print_recipe,
            &store,
            None,
            Some(ExportBackend::CpuF64),
        )
        .unwrap()
        .linear_rec2020;
    let (dd, db, dc) = quadrant_stats(&direct);
    assert!(
        db > dd + 0.05,
        "direct negative scan must be a positive image"
    );
    assert!(dc < 0.03, "neutral ramp should stay near-neutral: {dc}");
    let path_diff: f64 = print
        .data
        .iter()
        .zip(direct.data.iter())
        .map(|(a, b)| (to_f64(*a) - to_f64(*b)).abs())
        .sum::<f64>()
        / print.data.len() as f64;
    assert!(
        path_diff > 0.02,
        "direct DI scan must differ from the optical 2383 print path: {path_diff}"
    );

    // Control: raw negative scan without inversion is a negative image.
    let mut negative_recipe = base_recipe("kodak_vision3_250d");
    negative_recipe.scan_film = true;
    let raw_negative = engine
        .render_image(
            &input,
            &negative_recipe,
            &store,
            None,
            Some(ExportBackend::CpuF64),
        )
        .unwrap()
        .linear_rec2020;
    let (nd, nb, _) = quadrant_stats(&raw_negative);
    assert!(
        nd > nb + 0.02,
        "non-inverted scan_film negative should remain a negative image"
    );

    // Cinema printer timing uses the existing enlarger exposure/color controls.
    let mut timed = base_recipe("kodak_vision3_250d");
    // Lower exposure on the negative print film produces a brighter release print.
    timed.runtime.enlarger.print_exposure = 0.8;
    let timed_out = engine
        .render_image(&input, &timed, &store, None, Some(ExportBackend::CpuF64))
        .unwrap()
        .linear_rec2020;
    let (_, timed_bright, _) = quadrant_stats(&timed_out);
    assert!(
        timed_bright > pb + 0.01,
        "printer exposure timing should brighten the cinema print"
    );
}

#[test]
fn direct_negative_scan_does_not_change_positive_stock_scan() {
    let engine = StudioEngine::new_cpu_only(data_dir()).unwrap();
    let store = UserStore::new(std::env::temp_dir().join(format!(
        "spektrafilm-cinema-positive-test-{}",
        std::process::id()
    )));
    let input = synthetic_ramp(32, 16);
    let mut recipe = base_recipe("kodak_ektachrome_100");
    let normal = engine
        .render_image(&input, &recipe, &store, None, Some(ExportBackend::CpuF64))
        .unwrap()
        .linear_rec2020;
    recipe.direct_negative_scan = true;
    let flagged = engine
        .render_image(&input, &recipe, &store, None, Some(ExportBackend::CpuF64))
        .unwrap()
        .linear_rec2020;
    assert_eq!(normal.data, flagged.data);
}

#[test]
fn bundled_cinema_filming_negatives_target_bundled_cinema_prints() {
    let dir = data_dir().join("profiles");
    let mut cinema_films = 0usize;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let profile = spektrafilm_core::profile::load_profile(&path).unwrap();
        if profile.is_cinema() && profile.is_filming() && profile.is_negative() {
            cinema_films += 1;
            let target = match profile.info.target_print.as_deref() {
                Some(target) => target,
                // B&W cinema negatives such as Double-X fall back to the bundled
                // B&W cinema print film 2302 in the engine.
                None if profile.is_bw() => "kodak_2302",
                None => panic!("color cinema negative must declare target_print"),
            };
            let print_path = dir.join(format!("{target}.json"));
            assert!(
                print_path.is_file(),
                "missing target print profile {target} for {}",
                profile.info.stock.as_deref().unwrap_or("?")
            );
            let print = spektrafilm_core::profile::load_profile(&print_path).unwrap();
            assert!(print.is_cinema() && print.is_printing());
        }
    }
    assert!(cinema_films > 0, "expected bundled cinema negative stocks");
}

#[test]
fn direct_negative_scan_preserves_color_channel_ordering() {
    let engine = StudioEngine::new_cpu_only(data_dir()).unwrap();
    let store = UserStore::new(std::env::temp_dir().join(format!(
        "spektrafilm-cinema-color-test-{}",
        std::process::id()
    )));
    let mut input = ImageBuf::new(48, 24);
    for y in 0..24 {
        for x in 0..48 {
            let v = match x / 16 {
                0 => [0.6, 0.08, 0.08], // red
                1 => [0.08, 0.5, 0.08], // green
                _ => [0.08, 0.08, 0.6], // blue
            };
            input.set(x, y, [from_f64(v[0]), from_f64(v[1]), from_f64(v[2])]);
        }
    }
    let mut recipe = base_recipe("kodak_vision3_250d");
    recipe.direct_negative_scan = true;
    let out = engine
        .render_image(
            &input,
            &recipe,
            &store,
            None,
            Some(ExportBackend::CpuF64),
        )
        .unwrap()
        .linear_rec2020;
    for (band, dominant) in [(0u32, 0usize), (1, 1), (2, 2)] {
        let mut mean = [0.0f64; 3];
        let cx = band * 16 + 8;
        for y in 0..out.height {
            let px = out.get(cx, y);
            for c in 0..3 {
                mean[c] += to_f64(px[c]);
            }
        }
        let dom = (0..3).max_by(|&a, &b| mean[a].total_cmp(&mean[b])).unwrap();
        assert_eq!(
            dom, dominant,
            "band {band} should keep its dominant channel: {:?}",
            mean
        );
    }
}
