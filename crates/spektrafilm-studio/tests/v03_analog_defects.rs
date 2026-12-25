use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};
use spektrafilm_studio::analog_defects::{apply_light_leaks, apply_scratches_and_dust};
use spektrafilm_studio::{
    DefectPolarity, FullFrameCoord, LightLeakEdge, LightLeakParams, ScratchDustParams,
};

fn uniform_gray(w: u32, h: u32, v: f64) -> ImageBuf {
    let mut img = ImageBuf::new(w, h);
    for px in img.data.iter_mut() {
        *px = from_f64(v);
    }
    img
}

#[test]
fn test_defects_inactive_are_identity() {
    let img = uniform_gray(48, 36, 0.25);
    let ll = LightLeakParams::default();
    let sc = ScratchDustParams::default();
    let coord = FullFrameCoord::full(48, 36);

    let out_ll = apply_light_leaks(&img, &ll, coord);
    let out_sc = apply_scratches_and_dust(&img, &sc, false, false, coord);
    for (a, b) in out_ll.data.iter().zip(img.data.iter()) {
        assert!((to_f64(*a) - to_f64(*b)).abs() < 1e-12);
    }
    for (a, b) in out_sc.data.iter().zip(img.data.iter()) {
        assert!((to_f64(*a) - to_f64(*b)).abs() < 1e-12);
    }
}

#[test]
fn test_light_leak_warm_edge_monotonic_and_seed_deterministic() {
    let (w, h) = (96u32, 64u32);
    let img = uniform_gray(w, h, 0.15);
    let coord = FullFrameCoord::full(w, h);

    let p_low = LightLeakParams {
        active: true,
        edge: LightLeakEdge::Right,
        intensity: 0.4,
        width: 0.30,
        warmth: -0.2,
        seed: 1234,
        ..LightLeakParams::default()
    };
    let mut p_high = p_low.clone();
    p_high.intensity = 1.2;

    let mut p_other_seed = p_low.clone();
    p_other_seed.seed = 98765;

    let out_low_1 = apply_light_leaks(&img, &p_low, coord);
    let out_low_2 = apply_light_leaks(&img, &p_low, coord);
    let out_high = apply_light_leaks(&img, &p_high, coord);
    let out_seed = apply_light_leaks(&img, &p_other_seed, coord);

    // Deterministic repeatability
    for (a, b) in out_low_1.data.iter().zip(out_low_2.data.iter()) {
        assert!((to_f64(*a) - to_f64(*b)).abs() < 1e-12);
    }

    // Right edge receives strong warm R > G > B boost compared to left edge
    let mut left_r = 0.0_f64;
    let mut right_r = 0.0_f64;
    let mut right_g = 0.0_f64;
    let mut right_b = 0.0_f64;
    for y in 0..h {
        left_r += to_f64(out_low_1.get(2, y)[0]);
        let rpx = out_low_1.get(w - 2, y);
        right_r += to_f64(rpx[0]);
        right_g += to_f64(rpx[1]);
        right_b += to_f64(rpx[2]);
    }
    assert!(right_r > left_r * 1.4, "right leak ({right_r}) should exceed left ({left_r})");
    assert!(right_r > right_g && right_g > right_b, "warm leak should have R > G > B");

    // Monotonic intensity
    let mean_low: f64 = out_low_1.data.iter().map(|v| to_f64(*v)).sum::<f64>();
    let mean_high: f64 = out_high.data.iter().map(|v| to_f64(*v)).sum::<f64>();
    assert!(mean_high > mean_low * 1.15);

    // Different seed changes organic FBM pattern
    let seed_diff: f64 = out_low_1
        .data
        .iter()
        .zip(out_seed.data.iter())
        .map(|(a, b)| (to_f64(*a) - to_f64(*b)).abs())
        .sum();
    assert!(seed_diff > 0.5, "different seeds should alter organic light leak");
}

#[test]
fn test_scratches_bw_monochrome_and_color_emulsion_channels() {
    let (w, h) = (128u32, 128u32);
    let img = uniform_gray(w, h, 0.35);
    let coord = FullFrameCoord::full(w, h);
    let p = ScratchDustParams {
        active: true,
        polarity: DefectPolarity::Auto,
        scratch_density: 0.85,
        scratch_intensity: 0.80,
        scratch_width: 1.4,
        emulsion_color_scratches: 1.0,
        dust_density: 0.5,
        hair_fibers: 0.4,
        seed: 5555,
        ..ScratchDustParams::default()
    };

    let out_bw = apply_scratches_and_dust(&img, &p, false, true, coord);
    let mut max_bw_chroma = 0.0_f64;
    for px in out_bw.pixels() {
        let r = to_f64(px[0]);
        let g = to_f64(px[1]);
        let b = to_f64(px[2]);
        max_bw_chroma = max_bw_chroma.max((r - g).abs()).max((g - b).abs());
    }
    assert!(
        max_bw_chroma < 1e-4,
        "B&W film scratches must stay strictly monochrome, got {max_bw_chroma:.5}"
    );

    let out_color = apply_scratches_and_dust(&img, &p, false, false, coord);
    let mut max_color_chroma = 0.0_f64;
    for px in out_color.pixels() {
        let r = to_f64(px[0]);
        let g = to_f64(px[1]);
        let b = to_f64(px[2]);
        max_color_chroma = max_color_chroma.max((r - g).abs()).max((g - b).abs());
    }
    assert!(
        max_color_chroma > 0.05,
        "color film with emulsion_color_scratches=1.0 should produce colored layer scratches, got {max_color_chroma:.5}"
    );
}

#[test]
fn test_scratches_auto_polarity_negative_vs_positive() {
    let (w, h) = (128u32, 128u32);
    let img = uniform_gray(w, h, 0.35);
    let coord = FullFrameCoord::full(w, h);
    let p = ScratchDustParams {
        active: true,
        polarity: DefectPolarity::Auto,
        scratch_density: 0.75,
        scratch_intensity: 0.75,
        scratch_width: 1.5,
        emulsion_color_scratches: 0.0,
        dust_density: 0.75,
        hair_fibers: 0.5,
        seed: 7777,
        ..ScratchDustParams::default()
    };

    let base_sum: f64 = img.data.iter().map(|v| to_f64(*v)).sum();
    let neg_out = apply_scratches_and_dust(&img, &p, false, false, coord);
    let pos_out = apply_scratches_and_dust(&img, &p, true, false, coord);
    let neg_sum: f64 = neg_out.data.iter().map(|v| to_f64(*v)).sum();
    let pos_sum: f64 = pos_out.data.iter().map(|v| to_f64(*v)).sum();

    assert!(neg_sum > base_sum + 1.0, "negative auto polarity should yield bright scratches/dust");
    assert!(pos_sum < base_sum - 1.0, "positive/slide auto polarity should yield dark scratches/dust");
}

#[test]
fn test_defects_extreme_density_and_tiny_image_safe() {
    let ll = LightLeakParams {
        active: true,
        edge: LightLeakEdge::SprocketEdge,
        intensity: 2.0,
        width: 0.85,
        organic_roughness: 1.0,
        ..LightLeakParams::default()
    };
    let sc = ScratchDustParams {
        active: true,
        polarity: DefectPolarity::Mixed,
        scratch_density: 1.0,
        scratch_intensity: 1.0,
        scratch_width: 2.5,
        emulsion_color_scratches: 1.0,
        dust_density: 1.0,
        hair_fibers: 1.0,
        seed: 1,
        ..ScratchDustParams::default()
    };
    for (w, h) in [(1u32, 1u32), (3u32, 2u32)] {
        let img = uniform_gray(w, h, 1.5);
        let coord = FullFrameCoord::full(w, h);
        let a = apply_light_leaks(&img, &ll, coord);
        let b = apply_scratches_and_dust(&a, &sc, false, false, coord);
        assert_eq!(b.width, w);
        assert_eq!(b.height, h);
        for &v in &b.data {
            let f = to_f64(v);
            assert!(f.is_finite() && f >= 0.0);
        }
    }
}
