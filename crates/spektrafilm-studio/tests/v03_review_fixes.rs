use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};
use spektrafilm_studio::analog_defects::{apply_light_leaks, apply_scratches_and_dust};
use spektrafilm_studio::chromatic_aberration::{apply_chromatic_aberration, max_ca_padding_px};
use spektrafilm_studio::vintage_bokeh::{
    DepthMapBuf, apply_vintage_bokeh, evaluate_coc, max_bokeh_radius_px,
};
use spektrafilm_studio::{
    BokehStyle, ChromaticAberrationParams, DefectPolarity, DepthSource, ExportBackend,
    FullFrameCoord, LightLeakParams, ScratchDustParams, StudioEngine, StudioRecipe, UserStore,
    VintageBokehParams, render_image_tiled_with_depth,
};
use std::path::PathBuf;

fn repo_data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("data")
}

/// Finding #1 (Critical): combined swirl + anamorphic squeeze must multiply, not max.
#[test]
fn test_fix1_max_bokeh_radius_covers_swirl_times_anamorphic_squeeze() {
    let p = VintageBokehParams {
        active: true,
        style: BokehStyle::Anamorphic,
        blur_strength: 0.016,
        swirl_amount: 0.42,
        anamorphic_squeeze: 1.85,
        ..VintageBokehParams::default()
    };
    let full_long = 6000.0_f32;
    let actual_reach = (0.016 * full_long * (1.0 + 0.36 * 0.42) * 1.85).ceil() as u32;
    let pad = max_bokeh_radius_px(&p, full_long);
    assert!(
        pad >= actual_reach,
        "max_bokeh_radius_px ({pad}) must cover combined swirl*squeeze reach ({actual_reach})"
    );
}

/// Finding #2 (Critical): decentered + radial_power=3.0 lateral CA padding must cover far corner shift.
#[test]
fn test_fix2_max_ca_padding_covers_decentered_cubic_corner_shift() {
    let ca = ChromaticAberrationParams {
        active: true,
        lateral_strength: 1.0,
        red_cyan: 1.0,
        blue_yellow: -1.0,
        radial_power: 3.0,
        axial_strength: 0.0,
        center_x: 0.3,
        center_y: 0.7,
        ..ChromaticAberrationParams::default()
    };
    let full_long = 6000.0_f32;
    // Far corner r_norm ~ 1.4, r_norm^3 ~ 2.744, shift = 0.0065 * 6000 * 2.744 ~ 107 px
    let actual_shift = (0.0065 * full_long * 1.4_f32.powf(3.0)).ceil() as u32;
    let pad = max_ca_padding_px(&ca, full_long);
    assert!(
        pad >= actual_shift,
        "max_ca_padding_px ({pad}) must cover decentered cubic corner shift ({actual_shift})"
    );
}

/// Finding #3 (Critical): 64-px mip-aligned tiling parity at high blur radius (mip level 5+) +
/// anamorphic squeeze + decentered cubic CA + ExternalMap.
#[test]
fn test_fix3_high_mip_tiled_parity_with_anamorphic_decentered_ca_and_depth_map() {
    let engine = StudioEngine::new(repo_data_dir()).expect("engine");
    let tmp = std::env::temp_dir().join(format!("sf_fix3_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let store = UserStore::new(&tmp);

    // 6000x16 strip (only 96k px -> ~2s!) has full_long=6000 -> r_px = 240px -> LOD 5.19 (stride 32 & 64 px)!
    let (w, h) = (6000u32, 16u32);
    let mut img = ImageBuf::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let v = if (2100..2132).contains(&x) { 2.0 } else { 0.04 };
            img.set(x, y, [from_f64(v), from_f64(v), from_f64(v)]);
        }
    }
    let mut depth_vals = vec![1.0_f32; 64 * 4];
    depth_vals[0] = 0.0;
    let dmap = DepthMapBuf::new(64, 4, depth_vals).unwrap();

    let mut recipe = StudioRecipe::default();
    recipe.mode = spektrafilm_studio::WorkflowMode::LutPlusAnalogOptics;
    recipe.runtime.film_render.grain.active = false;
    recipe.runtime.film_render.halation.active = false;
    recipe.vintage_bokeh.active = true;
    recipe.vintage_bokeh.style = BokehStyle::HeliosSwirl;
    recipe.vintage_bokeh.depth_source = DepthSource::ExternalMap;
    recipe.vintage_bokeh.focus_depth = 0.0;
    recipe.vintage_bokeh.blur_strength = 0.04; // 240 px -> hits mip levels 5 & 6 (stride 64)!
    recipe.vintage_bokeh.swirl_amount = 0.45;
    recipe.vintage_bokeh.anamorphic_squeeze = 1.6;
    recipe.chromatic_aberration.active = true;
    recipe.chromatic_aberration.lateral_strength = 0.6;
    recipe.chromatic_aberration.radial_power = 3.0;
    recipe.chromatic_aberration.center_x = 0.35;
    recipe.chromatic_aberration.center_y = 0.65;

    let full = engine
        .render_image_with_context(
            &img,
            &recipe,
            &store,
            None,
            Some(ExportBackend::CpuF64),
            None,
            Some(&dmap),
        )
        .unwrap();

    let tiled = render_image_tiled_with_depth(
        &engine,
        &img,
        &recipe,
        &store,
        1536,
        64,
        Some(ExportBackend::CpuF64),
        Some(&dmap),
        None,
        None,
    )
    .unwrap();

    let mut max_diff = 0.0_f64;
    for (a, b) in full.linear_rec2020.data.iter().zip(tiled.linear_rec2020.data.iter()) {
        max_diff = max_diff.max((to_f64(*a) - to_f64(*b)).abs());
    }
    assert!(
        max_diff < 5e-4,
        "high-mip 6000px tiled parity failed (LOD 5-6 alignment / overlap): max_diff={max_diff:.6}"
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

/// Finding #4 (Important): Dark / positive-slide Auto polarity must NOT emit bright neon colored scratches.
#[test]
fn test_fix4_dark_polarity_color_scratches_stay_dark_not_bright_neon() {
    let (w, h) = (128u32, 128u32);
    let mut img = ImageBuf::new(w, h);
    for px in img.data.iter_mut() {
        *px = from_f64(0.45);
    }
    let sc = ScratchDustParams {
        active: true,
        polarity: DefectPolarity::Dark,
        scratch_density: 0.9,
        scratch_intensity: 0.9,
        scratch_width: 1.5,
        emulsion_color_scratches: 1.0,
        dust_density: 0.0,
        hair_fibers: 0.0,
        seed: 12345,
        ..ScratchDustParams::default()
    };
    let out = apply_scratches_and_dust(&img, &sc, true, false, FullFrameCoord::full(w, h));
    let mut max_val = 0.0_f64;
    for &v in &out.data {
        max_val = max_val.max(to_f64(v));
    }
    assert!(
        max_val <= 0.4501,
        "DefectPolarity::Dark colored scratches must darken (subtractive), not brighten above 0.45; got max={max_val:.4}"
    );
}

/// Finding #5 (Important): NaN depth maps and +Inf HDR pixels must yield finite, non-black-corrupted output.
#[test]
fn test_fix5_nan_depth_and_inf_hdr_inputs_yield_finite_nonnegative_rgb() {
    // 1. DepthMap containing NaN must sample finitely (never NaN)
    let dm = DepthMapBuf::new(4, 4, vec![f32::NAN; 16]).unwrap();
    let z = dm.sample_bilinear(0.5, 0.5);
    assert!(z.is_finite() && (0.0..=1.0).contains(&z), "NaN depth leaked: {z}");

    // 2. +Inf HDR pixel in bokeh, CA, and light leaks must never emit Inf or NaN
    let mut img = ImageBuf::new(16, 16);
    for px in img.data.iter_mut() {
        *px = from_f64(0.2);
    }
    img.set(12, 12, [from_f64(f64::INFINITY), from_f64(f64::NAN), from_f64(0.5)]);
    let coord = FullFrameCoord::full(16, 16);

    let bk = VintageBokehParams {
        active: true,
        blur_strength: 0.04,
        ..VintageBokehParams::default()
    };
    let a = apply_vintage_bokeh(&img, &bk, None, coord);
    let ca = ChromaticAberrationParams {
        active: true,
        lateral_strength: 0.8,
        axial_strength: 0.8,
        ..ChromaticAberrationParams::default()
    };
    let b = apply_chromatic_aberration(&a, &ca, &bk, None, coord);
    let ll = LightLeakParams {
        active: true,
        intensity: 1.0,
        ..LightLeakParams::default()
    };
    let c = apply_light_leaks(&b, &ll, coord);

    for &v in &c.data {
        let f = to_f64(v);
        assert!(f.is_finite() && f >= 0.0, "non-finite or negative pixel leaked: {f}");
    }
}

/// Finding #6 (Important): Ultra-tall panorama (aspect < 0.4) tiled vs full-frame defect parity
/// (exact cell-containment is additionally proven in `analog_defects::tests::test_spatial_grid_exact_equivalence_on_ultra_tall_panorama`).
#[test]
fn test_fix6_ultra_tall_panorama_no_grid_cell_clipping() {
    let (w, h) = (80u32, 400u32); // aspect = 0.20 (< 0.4)
    let mut img = ImageBuf::new(w, h);
    for px in img.data.iter_mut() {
        *px = from_f64(0.2);
    }
    let sc = ScratchDustParams {
        active: true,
        polarity: DefectPolarity::Bright,
        scratch_density: 0.8,
        dust_density: 1.0,
        hair_fibers: 0.8,
        scratch_width: 2.5,
        scratch_intensity: 1.0,
        emulsion_color_scratches: 0.5,
        seed: 4242,
        ..ScratchDustParams::default()
    };
    let full = apply_scratches_and_dust(&img, &sc, false, false, FullFrameCoord::full(w, h));
    // Verify a right-half cropped tile matches the exact same region of the full ultra-tall render
    let mut tile_in = ImageBuf::new(40, 200);
    for px in tile_in.data.iter_mut() {
        *px = from_f64(0.2);
    }
    let tile_out = apply_scratches_and_dust(
        &tile_in,
        &sc,
        false,
        false,
        FullFrameCoord {
            full_width: w,
            full_height: h,
            origin_x: 40,
            origin_y: 100,
        },
    );
    let mut max_diff = 0.0_f64;
    for y in 0..200 {
        for x in 0..40 {
            for c in 0..3 {
                let a = to_f64(full.get(40 + x, 100 + y)[c]);
                let b = to_f64(tile_out.get(x, y)[c]);
                max_diff = max_diff.max((a - b).abs());
            }
        }
    }
    assert!(
        max_diff < 1e-12,
        "ultra-tall panorama tile mismatch: max_diff={max_diff}"
    );
}

/// Finding #7 (Important): Increasing `zone_aspect` must reshape the focus ellipse (area-preserving)
/// rather than inflating both axes simultaneously.
#[test]
fn test_fix7_zone_aspect_is_area_preserving_ellipse_not_inflation() {
    let p_circle = VintageBokehParams {
        active: true,
        focus_x: 0.5,
        focus_y: 0.5,
        focus_radius: 0.25,
        falloff: 0.20,
        zone_aspect: 1.0,
        ..VintageBokehParams::default()
    };
    let mut p_wide = p_circle.clone();
    p_wide.zone_aspect = 2.5;

    // Sample fraction of image pixels inside sharp core (coc < 0.05) on a 1:1 grid
    let mut sharp_circle = 0usize;
    let mut sharp_wide = 0usize;
    for yi in 0..100 {
        for xi in 0..100 {
            let nx = (xi as f32 + 0.5) / 100.0;
            let ny = (yi as f32 + 0.5) / 100.0;
            if evaluate_coc(nx, ny, 1.0, &p_circle, None) < 0.05 {
                sharp_circle += 1;
            }
            if evaluate_coc(nx, ny, 1.0, &p_wide, None) < 0.05 {
                sharp_wide += 1;
            }
        }
    }
    let ratio = sharp_wide as f32 / sharp_circle.max(1) as f32;
    assert!(
        (0.80..=1.20).contains(&ratio),
        "zone_aspect=2.5 should preserve sharp-zone area (~1.0x), not inflate it (got ratio={ratio:.2}x, circle={sharp_circle}, wide={sharp_wide})"
    );
}
