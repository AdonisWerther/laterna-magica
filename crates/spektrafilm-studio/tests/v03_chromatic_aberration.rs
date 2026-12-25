use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};
use spektrafilm_studio::chromatic_aberration::{apply_chromatic_aberration, max_ca_padding_px};
use spektrafilm_studio::{ChromaticAberrationParams, FullFrameCoord, VintageBokehParams};

#[test]
fn test_ca_inactive_is_identity() {
    let mut img = ImageBuf::new(32, 24);
    for y in 0..24 {
        for x in 0..32 {
            img.set(x, y, [from_f64(0.2), from_f64(0.4), from_f64(0.6)]);
        }
    }
    let ca = ChromaticAberrationParams::default();
    let bk = VintageBokehParams::default();
    assert!(!ca.active);
    let out = apply_chromatic_aberration(&img, &ca, &bk, None, FullFrameCoord::full(32, 24));
    for (a, b) in out.data.iter().zip(img.data.iter()) {
        assert!((to_f64(*a) - to_f64(*b)).abs() < 1e-12);
    }
}

#[test]
fn test_lateral_ca_preserves_neutral_gray_and_disperses_corner_edge() {
    let (w, h) = (128u32, 96u32);
    // 1. Uniform neutral gray stays strictly neutral everywhere
    let mut gray = ImageBuf::new(w, h);
    for px in gray.data.iter_mut() {
        *px = from_f64(0.35);
    }
    let ca = ChromaticAberrationParams {
        active: true,
        lateral_strength: 0.85,
        red_cyan: 1.0,
        blue_yellow: -1.0,
        radial_power: 2.0,
        axial_strength: 0.0,
        ..ChromaticAberrationParams::default()
    };
    let bk = VintageBokehParams::default();
    assert!(max_ca_padding_px(&ca, 128.0) >= 1);

    let out_gray = apply_chromatic_aberration(&gray, &ca, &bk, None, FullFrameCoord::full(w, h));
    for px in out_gray.pixels() {
        let r = to_f64(px[0]);
        let g = to_f64(px[1]);
        let b = to_f64(px[2]);
        assert!(
            (r - g).abs() < 1e-5 && (g - b).abs() < 1e-5,
            "neutral gray drifted: ({r}, {g}, {b})"
        );
    }

    // 2. High-contrast vertical edge near right border shows R-B dispersion, center stays clean
    let mut edge = ImageBuf::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let v = if x >= 114 { 0.9 } else { 0.05 };
            edge.set(x, y, [from_f64(v), from_f64(v), from_f64(v)]);
        }
    }
    let out_edge = apply_chromatic_aberration(&edge, &ca, &bk, None, FullFrameCoord::full(w, h));
    let mut max_rb_sep = 0.0_f64;
    for x in 110..118 {
        let px = out_edge.get(x, h / 2);
        max_rb_sep = max_rb_sep.max((to_f64(px[0]) - to_f64(px[2])).abs());
    }
    assert!(
        max_rb_sep > 0.08,
        "expected visible lateral R-B dispersion near edge, got {max_rb_sep:.4}"
    );
}

#[test]
fn test_axial_loca_fringes_specular_edges_not_flat_sky() {
    let (w, h) = (96u32, 96u32);
    let mut img = ImageBuf::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let bright = (24..72).contains(&x) && (24..72).contains(&y);
            let v = if bright { 1.2 } else { 0.02 };
            img.set(x, y, [from_f64(v), from_f64(v), from_f64(v)]);
        }
    }
    let ca = ChromaticAberrationParams {
        active: true,
        lateral_strength: 0.0,
        axial_strength: 0.85,
        axial_threshold: 0.45,
        axial_purple_green: -0.6, // purple/magenta dominant
        ..ChromaticAberrationParams::default()
    };
    let bk = VintageBokehParams::default();
    let out = apply_chromatic_aberration(&img, &ca, &bk, None, FullFrameCoord::full(w, h));

    // Flat bright interior (48, 48) must stay neutral (not tinted!)
    let center = out.get(48, 48);
    assert!(
        (to_f64(center[0]) - to_f64(center[1])).abs() < 1e-3
            && (to_f64(center[2]) - to_f64(center[1])).abs() < 1e-3,
        "flat bright interior should not be tinted: {:?}",
        center
    );

    // Dark side immediately outside the bright border (23, 48) should receive purple/magenta fringe
    let mut max_purple = 0.0_f64;
    for x in 20..=24 {
        let px = out.get(x, 48);
        let purple_excess = 0.5 * (to_f64(px[0]) + to_f64(px[2])) - to_f64(px[1]);
        max_purple = max_purple.max(purple_excess);
    }
    assert!(
        max_purple > 0.01,
        "expected purple fringe on high-contrast specular border, got {max_purple:.5}"
    );
}

#[test]
fn test_ca_decentered_and_tiny_image_safe() {
    let ca = ChromaticAberrationParams {
        active: true,
        lateral_strength: 1.0,
        axial_strength: 1.0,
        center_x: 0.3,
        center_y: 0.7,
        ..ChromaticAberrationParams::default()
    };
    let bk = VintageBokehParams::default();
    for (w, h) in [(1u32, 1u32), (3u32, 2u32)] {
        let mut img = ImageBuf::new(w, h);
        for px in img.data.iter_mut() {
            *px = from_f64(1.8);
        }
        let out = apply_chromatic_aberration(&img, &ca, &bk, None, FullFrameCoord::full(w, h));
        assert_eq!(out.width, w);
        assert_eq!(out.height, h);
        for &v in &out.data {
            let f = to_f64(v);
            assert!(f.is_finite() && f >= 0.0);
        }
    }
}
