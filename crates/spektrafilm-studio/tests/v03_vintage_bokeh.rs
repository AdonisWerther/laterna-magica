use std::sync::atomic::AtomicBool;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};
use spektrafilm_studio::vintage_bokeh::{
    DepthMapBuf, apply_vintage_bokeh, apply_vintage_bokeh_cancellable, evaluate_coc,
    max_bokeh_radius_px,
};
use spektrafilm_studio::{BokehStyle, DepthSource, FullFrameCoord, VintageBokehParams};

#[test]
fn test_bokeh_inactive_is_identity() {
    let mut img = ImageBuf::new(32, 24);
    for y in 0..24 {
        for x in 0..32 {
            img.set(x, y, [from_f64(x as f64 / 32.0), from_f64(y as f64 / 24.0), from_f64(0.3)]);
        }
    }
    let params = VintageBokehParams::default();
    assert!(!params.active);
    let out = apply_vintage_bokeh(&img, &params, None, FullFrameCoord::full(32, 24));
    assert_eq!(out.data.len(), img.data.len());
    for (a, b) in out.data.iter().zip(img.data.iter()) {
        assert!((to_f64(*a) - to_f64(*b)).abs() < 1e-12);
    }
}

#[test]
fn test_bokeh_sharp_center_preserved_and_corners_swirl() {
    let (w, h) = (96u32, 64u32);
    let mut img = ImageBuf::new(w, h);
    // Sharp checkerboard inside center, bright point light near top-right corner
    for y in 0..h {
        for x in 0..w {
            let cx = x as i32 - (w as i32 / 2);
            let cy = y as i32 - (h as i32 / 2);
            let v = if cx.abs() < 8 && cy.abs() < 8 {
                if ((x + y) % 2) == 0 { 0.8 } else { 0.1 }
            } else {
                0.02
            };
            img.set(x, y, [from_f64(v), from_f64(v), from_f64(v)]);
        }
    }
    // Place bright specular point light near upper-right corner (82, 10)
    let (px0, py0) = (82u32, 10u32);
    img.set(px0, py0, [from_f64(3.0), from_f64(3.0), from_f64(3.0)]);

    let params = VintageBokehParams {
        active: true,
        style: BokehStyle::HeliosSwirl,
        focus_x: 0.5,
        focus_y: 0.5,
        focus_radius: 0.22,
        falloff: 0.25,
        blur_strength: 0.04,
        swirl_amount: 0.95,
        ring_strength: 0.0,
        highlight_boost: 0.8,
        optical_vignette: 0.0,
        ..VintageBokehParams::default()
    };

    assert!(max_bokeh_radius_px(&params, 96.0) >= 3);
    let out = apply_vintage_bokeh(&img, &params, None, FullFrameCoord::full(w, h));

    // Center pixels inside focus_radius must remain unblurred
    let mut mae = 0.0;
    let mut count = 0.0;
    for y in (h / 2 - 5)..=(h / 2 + 5) {
        for x in (w / 2 - 5)..=(w / 2 + 5) {
            let a = to_f64(img.get(x, y)[0]);
            let b = to_f64(out.get(x, y)[0]);
            mae += (a - b).abs();
            count += 1.0;
        }
    }
    assert!(mae / count < 1e-4, "center MAE too high: {}", mae / count);

    // Measure radial vs tangential spread of the blurred corner point light
    let rx = px0 as f64 - w as f64 * 0.5;
    let ry = py0 as f64 - h as f64 * 0.5;
    let rlen = rx.hypot(ry);
    let (rhat_x, rhat_y) = (rx / rlen, ry / rlen);
    let (that_x, that_y) = (-rhat_y, rhat_x);

    let mut rad_var = 0.0;
    let mut tan_var = 0.0;
    let mut w_sum = 0.0;
    for y in 2..20 {
        for x in 72..92 {
            let excess = (to_f64(out.get(x, y)[0]) - 0.025).max(0.0);
            if excess > 1e-4 {
                let dx = x as f64 - px0 as f64;
                let dy = y as f64 - py0 as f64;
                let dr = dx * rhat_x + dy * rhat_y;
                let dt = dx * that_x + dy * that_y;
                rad_var += excess * dr * dr;
                tan_var += excess * dt * dt;
                w_sum += excess;
            }
        }
    }
    assert!(w_sum > 0.01, "corner point light did not produce bokeh");
    assert!(
        tan_var > rad_var * 1.15,
        "Helios cat's-eye swirl should stretch tangentially (tan_var={tan_var:.4} vs rad_var={rad_var:.4})"
    );
}

#[test]
fn test_soap_bubble_point_light_has_bright_rim() {
    let (w, h) = (128u32, 128u32);
    let mut img = ImageBuf::new(w, h);
    for px in img.data.iter_mut() {
        *px = from_f64(0.01);
    }
    // Single bright point light in defocused outer zone (100, 64)
    let (lx, ly) = (100u32, 64u32);
    img.set(lx, ly, [from_f64(3.0), from_f64(3.0), from_f64(3.0)]);

    let params = VintageBokehParams {
        active: true,
        style: BokehStyle::SoapBubble,
        focus_x: 0.25,
        focus_y: 0.5,
        focus_radius: 0.12,
        falloff: 0.15,
        blur_strength: 0.04, // ~5.12 px radius -> clear inner core vs outer ring
        swirl_amount: 0.0,
        ring_strength: 0.95,
        highlight_boost: 1.2,
        optical_vignette: 0.0,
        ..VintageBokehParams::default()
    };

    let out = apply_vintage_bokeh(&img, &params, None, FullFrameCoord::full(w, h));
    let r_px = 0.04 * 128.0_f64;

    let mut core_sum = 0.0_f64;
    let mut core_n = 0.0_f64;
    let mut rim_sum = 0.0_f64;
    let mut rim_n = 0.0_f64;
    for y in (ly - 8)..=(ly + 8) {
        for x in (lx - 8)..=(lx + 8) {
            let d = ((x as f64 - lx as f64).hypot(y as f64 - ly as f64)) / r_px;
            let val = (to_f64(out.get(x, y)[0]) - 0.01).max(0.0);
            if d <= 0.35 {
                core_sum += val;
                core_n += 1.0;
            } else if (0.65..=1.05).contains(&d) {
                rim_sum += val;
                rim_n += 1.0;
            }
        }
    }
    let core_avg = core_sum / core_n.max(1.0);
    let rim_avg = rim_sum / rim_n.max(1.0);
    assert!(
        rim_avg > core_avg * 1.15,
        "SoapBubble ring should be brighter at rim ({rim_avg:.5}) than inner core ({core_avg:.5})"
    );
}

#[test]
fn test_external_depth_map_focus_plane_and_invert() {
    // Photo 64x64 with fine stripes everywhere; depth map intentionally different aspect/resolution (32x16)
    let mut img = ImageBuf::new(64, 64);
    for y in 0..64 {
        for x in 0..64 {
            let v = if (x % 2) == 0 { 0.85 } else { 0.05 };
            img.set(x, y, [from_f64(v), from_f64(v), from_f64(v)]);
        }
    }
    let mut depth_data = vec![0.0f32; 32 * 16];
    for y in 0..16 {
        for x in 0..32 {
            depth_data[y * 32 + x] = if x < 16 { 0.2 } else { 0.9 };
        }
    }
    let dmap = DepthMapBuf::new(32, 16, depth_data).unwrap();

    // Non-inverted: focus_depth = 0.2 -> left sharp, right blurred
    let mut p = VintageBokehParams {
        active: true,
        depth_source: DepthSource::ExternalMap,
        focus_depth: 0.2,
        invert_depth: false,
        focus_radius: 0.15,
        falloff: 0.25,
        blur_strength: 0.04,
        optical_vignette: 0.0,
        ..VintageBokehParams::default()
    };
    let out1 = apply_vintage_bokeh(&img, &p, Some(&dmap), FullFrameCoord::full(64, 64));
    let left_diff1 = (to_f64(out1.get(10, 32)[0]) - to_f64(img.get(10, 32)[0])).abs();
    let right_diff1 = (to_f64(out1.get(52, 32)[0]) - to_f64(img.get(52, 32)[0])).abs();
    assert!(left_diff1 < 1e-4, "left in-focus plane should be sharp, got {left_diff1}");
    assert!(right_diff1 > 0.15, "right out-of-focus plane should blur, got {right_diff1}");

    // Inverted disparity: right becomes 1.0 - 0.9 = 0.1 -> focus_depth = 0.1 keeps right sharp, blurs left
    p.invert_depth = true;
    p.focus_depth = 0.1;
    let out2 = apply_vintage_bokeh(&img, &p, Some(&dmap), FullFrameCoord::full(64, 64));
    let left_diff2 = (to_f64(out2.get(10, 32)[0]) - to_f64(img.get(10, 32)[0])).abs();
    let right_diff2 = (to_f64(out2.get(52, 32)[0]) - to_f64(img.get(52, 32)[0])).abs();
    assert!(right_diff2 < 1e-4, "inverted right should be sharp, got {right_diff2}");
    assert!(left_diff2 > 0.15, "inverted left should blur, got {left_diff2}");
}

#[test]
fn test_auto_ai_fallback_and_degenerate_inputs() {
    let p = VintageBokehParams {
        active: true,
        depth_source: DepthSource::AutoAi,
        focus_radius: 0.0,
        falloff: 0.05,
        blur_strength: 0.04,
        ..VintageBokehParams::default()
    };
    assert!(evaluate_coc(0.5, 0.5, 1.0, &p, None).is_finite());

    for (w, h) in [(1u32, 1u32), (3u32, 2u32)] {
        let mut img = ImageBuf::new(w, h);
        for px in img.data.iter_mut() {
            *px = from_f64(2.5);
        }
        let out = apply_vintage_bokeh(&img, &p, None, FullFrameCoord::full(w, h));
        assert_eq!(out.width, w);
        assert_eq!(out.height, h);
        for &v in &out.data {
            let f = to_f64(v);
            assert!(f.is_finite() && f >= 0.0);
        }
    }
}

#[test]
fn test_bokeh_cooperative_cancellation_aborts_immediately() {
    let img = ImageBuf::new(64, 48);
    let p = VintageBokehParams {
        active: true,
        blur_strength: 0.03,
        ..VintageBokehParams::default()
    };
    let cancel = AtomicBool::new(true);
    let res = apply_vintage_bokeh_cancellable(&img, &p, None, FullFrameCoord::full(64, 48), Some(&cancel));
    assert!(res.is_none(), "pre-cancelled bokeh render must abort and return None");
}
