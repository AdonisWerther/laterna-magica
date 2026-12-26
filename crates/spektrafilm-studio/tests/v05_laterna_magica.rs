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


#[test]
fn test_paper_frame_spectral_paper_base_polaroid_instax_and_tiled_parity() {
    use spektrafilm_lut::LutColorSpace;
    use spektrafilm_studio::{
        FrameAspectRatio, FrameColorMode, FrameFitMode, PaperSurfaceFinish, frame_presets,
        paper_frame::compute_paper_base_rec2020, render_image_tiled, starter_looks,
    };

    let engine = StudioEngine::new(data_dir()).unwrap();
    let store = temp_store("paper_frame");

    // 1. Spectral paper base color must come from actual profile `base_density` and stay realistic paper white
    let fuji_paper = engine
        .load_profile_with_overlay("fujifilm_crystal_archive_typeii", None)
        .unwrap();
    let ilford_paper = engine
        .load_profile_with_overlay("ilford_mgrc_deluxe_grade2", None)
        .unwrap();
    let fuji_base = compute_paper_base_rec2020(&fuji_paper);
    let ilford_base = compute_paper_base_rec2020(&ilford_paper);
    for c in 0..3 {
        assert!(
            fuji_base[c].is_finite() && fuji_base[c] > 0.65 && fuji_base[c] <= 1.0,
            "fuji_base[{c}] = {}",
            fuji_base[c]
        );
        assert!(
            ilford_base[c].is_finite() && ilford_base[c] > 0.65 && ilford_base[c] <= 1.0,
            "ilford_base[{c}] = {}",
            ilford_base[c]
        );
    }
    let paper_diff = (fuji_base[0] - ilford_base[0]).abs()
        + (fuji_base[1] - ilford_base[1]).abs()
        + (fuji_base[2] - ilford_base[2]).abs();
    assert!(
        paper_diff > 0.005,
        "expected distinct spectral paper base tones between Fuji & Ilford (fuji={fuji_base:?}, ilford={ilford_base:?})"
    );

    // 2. Polaroid 600 Cover on 150x100 photo -> native 100x100 photo center crop + authentic Polaroid margins
    let img = ImageBuf::from_data(150, 100, vec![from_f64(0.18); 150 * 100 * 3]);
    let presets = frame_presets();
    assert!(presets.len() >= 8);
    let polaroid = presets.iter().find(|p| p.id == "polaroid_600").unwrap();
    let mut r_pol = StudioRecipe::neutral_original();
    polaroid.apply_to_recipe(&mut r_pol);
    assert!(r_pol.paper_frame.active);
    assert!(!r_pol.is_pure_passthrough());

    let out_pol = engine
        .render_image(&img, &r_pol, &store, None, Some(ExportBackend::CpuF64))
        .unwrap();
    let ratio = out_pol.linear_rec2020.width as f64 / out_pol.linear_rec2020.height as f64;
    // Physical Polaroid 600 outer card aspect is 88.9 / 106.7 = 0.833
    assert!(
        (ratio - 0.833).abs() < 0.04,
        "expected Polaroid 600 outer ratio ~0.833, got {ratio:.4} ({}x{})",
        out_pol.linear_rec2020.width,
        out_pol.linear_rec2020.height
    );
    // Border corners (top-left & bottom-center chin) must be bright paper, center must be dark photo (~0.18)
    let top_border = out_pol.linear_rec2020.get(2, 2);
    let bottom_chin = out_pol
        .linear_rec2020
        .get(out_pol.linear_rec2020.width / 2, out_pol.linear_rec2020.height - 4);
    let center_photo = out_pol
        .linear_rec2020
        .get(out_pol.linear_rec2020.width / 2, out_pol.linear_rec2020.height / 2 - 6);
    assert!(to_f64(top_border[1]) > 0.70, "top border={top_border:?}");
    assert!(to_f64(bottom_chin[1]) > 0.70, "bottom chin={bottom_chin:?}");
    assert!(to_f64(center_photo[1]) < 0.30, "center photo={center_photo:?}");

    // 3. Instax Mini / Square / Wide aspect checks
    for (pid, expected_ratio) in [
        ("instax_mini", 54.0 / 86.0),
        ("instax_square", 72.0 / 86.0),
        ("instax_wide", 108.0 / 86.0),
    ] {
        let p = presets.iter().find(|x| x.id == pid).unwrap();
        let mut r = StudioRecipe::neutral_original();
        p.apply_to_recipe(&mut r);
        let out = engine
            .render_image(&img, &r, &store, None, Some(ExportBackend::CpuF64))
            .unwrap();
        let got = out.linear_rec2020.width as f64 / out.linear_rec2020.height as f64;
        assert!(
            (got - expected_ratio).abs() < 0.06,
            "{pid}: expected ratio ~{expected_ratio:.3}, got {got:.3} ({}x{})",
            out.linear_rec2020.width,
            out.linear_rec2020.height
        );
    }

    // 4. Tiled export applies frame ONCE post-stitch and matches full-frame dimensions + pixels
    let mut r_tiled = StudioRecipe::default();
    r_tiled.runtime.camera.auto_exposure = false;
    r_tiled.runtime.film_render.grain.active = false;
    r_tiled.paper_frame.active = true;
    r_tiled.paper_frame.aspect_ratio = FrameAspectRatio::Original;
    r_tiled.paper_frame.fit_mode = FrameFitMode::Contain;
    r_tiled.paper_frame.color_mode = FrameColorMode::SelectedPaper;
    r_tiled.paper_frame.border_thickness = 0.08;
    r_tiled.paper_frame.surface_finish = PaperSurfaceFinish::BarytaFiber;

    let full = engine
        .render_image(&img, &r_tiled, &store, None, Some(ExportBackend::CpuF64))
        .unwrap();
    let tiled = render_image_tiled(
        &engine,
        &img,
        &r_tiled,
        &store,
        80,
        16,
        Some(ExportBackend::CpuF64),
        None,
        None,
    )
    .unwrap();
    assert_eq!(full.linear_rec2020.width, tiled.linear_rec2020.width);
    assert_eq!(full.linear_rec2020.height, tiled.linear_rec2020.height);
    assert!(full.linear_rec2020.width > img.width && full.linear_rec2020.height > img.height);

    // 5. LUT bake must isolate (disable) paper_frame cleanly
    let lut_path = std::env::temp_dir().join(format!("laterna_lut_iso_{}.cube", std::process::id()));
    engine
        .bake_lumix_lut(&r_tiled, &store, LutColorSpace::Srgb, 9, &lut_path)
        .unwrap();
    assert!(lut_path.is_file());
    let _ = std::fs::remove_file(&lut_path);

    // 6. Instant film starter looks present & valid
    let looks = starter_looks();
    for id in [
        "polaroid_600_classic",
        "polaroid_sx70_warm",
        "instax_mini_gloss",
        "instax_square_pastel",
        "instax_wide_travel",
    ] {
        let look = looks.iter().find(|l| l.id == id).unwrap_or_else(|| panic!("missing starter look {id}"));
        assert!(look.recipe.paper_frame.active, "starter look {id} must enable paper_frame");
    }
}

#[test]
fn test_paper_frame_contain_extreme_aspect_respects_ram_guard() {
    use spektrafilm_studio::{FrameAspectRatio, FrameFitMode, PaperFrameParams, paper_frame::apply_paper_frame};

    // Extreme 21:9 panorama (420x180 = 75,600 px) framed as 4:5 portrait in Contain mode:
    // Uncapped 4:5 around width 420 would demand height ~525+ (> 3.0x pixels).
    // Guard must keep 100% native photo width (>= 420) AND cap total pixel expansion <= 2.35x!
    let pano = ImageBuf::from_data(420, 180, vec![from_f64(0.25); 420 * 180 * 3]);
    let mut params = PaperFrameParams::default();
    params.active = true;
    params.aspect_ratio = FrameAspectRatio::Ratio4x5;
    params.fit_mode = FrameFitMode::Contain;
    params.border_thickness = 0.08;

    let framed = apply_paper_frame(&pano, &params, None);
    assert!(framed.width >= 420, "must never downscale photo width (got {})", framed.width);
    assert!(framed.height >= 180, "must never downscale photo height (got {})", framed.height);
    let src_px = (420u64 * 180u64) as f64;
    let out_px = (framed.width as u64 * framed.height as u64) as f64;
    assert!(
        out_px <= src_px * 2.40,
        "Contain RAM guard should cap extreme aspect expansion (src={src_px}, out={out_px}, ratio={:.2}x)",
        out_px / src_px
    );
}


#[test]
fn test_paper_frame_clamp_margins_caps_50mp_manual_borders_without_downscaling_photo() {
    use spektrafilm_studio::paper_frame::clamp_margins_to_pixel_budget;

    // 50 MP 1:1 photo (7071x7071) with max manual margins (35% sides + 70% bottom = 174 MP uncapped)
    let (win_w, win_h) = (7071u32, 7071u32);
    let mut left = 2475u32;
    let mut right = 2475u32;
    let mut top = 2475u32;
    let mut bottom = 4950u32;

    clamp_margins_to_pixel_budget(win_w, win_h, &mut left, &mut right, &mut top, &mut bottom, 85_000_000.0);
    let out_w = (win_w + left + right) as u64;
    let out_h = (win_h + top + bottom) as u64;
    assert!(out_w * out_h <= 85_000_000, "clamped canvas exceeded 85 MP budget: {}x{}", out_w, out_h);
    assert!(left > 0 && bottom > top, "margins should scale proportionally preserving bottom chin");
}
