use std::path::PathBuf;

use image::{DynamicImage, ImageBuffer, Rgba};
use img_parts::ImageICC;
use img_parts::jpeg::{Jpeg, JpegSegment, markers};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::from_f64;
use spektrafilm_studio::{
    ExportBackend, ExportFormat, ExportParams, WorkingColorSpace, inspect_image, load_image,
    save_image,
};

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("data")
}

/// Minimal valid little-endian EXIF APP1 payload carrying Orientation = `orient` (1..=8).
fn minimal_exif_orientation(orient: u16) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(b"Exif\0\0");
    // TIFF header: II, 42, offset to IFD0 = 8
    b.extend_from_slice(b"II");
    b.extend_from_slice(&42u16.to_le_bytes());
    b.extend_from_slice(&8u32.to_le_bytes());
    // IFD0: 1 entry
    b.extend_from_slice(&1u16.to_le_bytes());
    // Tag 0x0112 (Orientation), type SHORT (3), count 1, value = orient
    b.extend_from_slice(&0x0112u16.to_le_bytes());
    b.extend_from_slice(&3u16.to_le_bytes());
    b.extend_from_slice(&1u32.to_le_bytes());
    b.extend_from_slice(&orient.to_le_bytes());
    b.extend_from_slice(&0u16.to_le_bytes());
    // Next IFD = 0
    b.extend_from_slice(&0u32.to_le_bytes());
    b
}

#[test]
fn test_exif_orientation_6_loads_upright() {
    let tmp = std::env::temp_dir().join(format!("sf_orient6_{}.jpg", std::process::id()));
    let rgb = ImageBuffer::from_fn(8, 4, |x, _y| {
        if x < 4 {
            image::Rgb([220u8, 40, 40])
        } else {
            image::Rgb([40u8, 40, 220])
        }
    });
    let mut jpg_bytes = Vec::new();
    DynamicImage::ImageRgb8(rgb)
        .write_to(
            &mut std::io::Cursor::new(&mut jpg_bytes),
            image::ImageFormat::Jpeg,
        )
        .unwrap();

    let mut jpeg = Jpeg::from_bytes(jpg_bytes.into()).unwrap();
    jpeg.segments_mut().insert(
        1,
        JpegSegment::new_with_contents(markers::APP1, minimal_exif_orientation(6).into()),
    );
    let mut out_bytes = Vec::new();
    jpeg.encoder().write_to(&mut out_bytes).unwrap();
    std::fs::write(&tmp, out_bytes).unwrap();

    let loaded = load_image(&tmp, WorkingColorSpace::Srgb).expect("load oriented jpeg");
    assert_eq!(loaded.linear_rec2020.width, 4);
    assert_eq!(loaded.linear_rec2020.height, 8);
    assert_eq!(loaded.metadata.original_width, 4);
    assert_eq!(loaded.metadata.original_height, 8);

    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn test_adobe_rgb_jpeg_embeds_icc_and_auto_detects() {
    let tmp = std::env::temp_dir().join(format!("sf_adobergb_{}.jpg", std::process::id()));
    let mut img = ImageBuf::new(6, 4);
    for y in 0..4 {
        for x in 0..6 {
            img.set(x, y, [from_f64(0.30), from_f64(0.50), from_f64(0.20)]);
        }
    }
    let export = ExportParams {
        format: ExportFormat::Jpeg,
        jpeg_quality: 98,
        output_color_space: WorkingColorSpace::AdobeRgb,
        backend: ExportBackend::GpuF32,
    };
    save_image(&tmp, &img, &export, &data_dir(), None).expect("save adobe rgb jpeg");

    let raw = std::fs::read(&tmp).unwrap();
    let jpeg = Jpeg::from_bytes(raw.into()).unwrap();
    let icc = jpeg.icc_profile().expect("embedded ICC profile present");
    let expected_icc = std::fs::read(data_dir().join("icc").join("AdobeCompat-v4.icc")).unwrap();
    assert_eq!(icc.as_ref(), expected_icc.as_slice());

    let reloaded = load_image(&tmp, WorkingColorSpace::Srgb).expect("reload adobe rgb jpeg");
    assert_eq!(
        reloaded.metadata.detected_icc,
        Some(WorkingColorSpace::AdobeRgb)
    );
    let px = reloaded.linear_rec2020.get(3, 2);
    assert!((px[0] as f64 - 0.30).abs() < 0.03, "r={}", px[0]);
    assert!((px[1] as f64 - 0.50).abs() < 0.03, "g={}", px[1]);
    assert!((px[2] as f64 - 0.20).abs() < 0.03, "b={}", px[2]);

    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn test_exif_preserved_and_orientation_reset_to_1_on_jpeg_export() {
    let base = std::env::temp_dir().join(format!("sf_exif_preserve_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();

    let src = base.join("portrait_in.jpg");
    let dst = base.join("portrait_out.jpg");
    let rgb = ImageBuffer::from_fn(8, 4, |_, _| image::Rgb([180u8, 120, 80]));
    let mut jpg_bytes = Vec::new();
    DynamicImage::ImageRgb8(rgb)
        .write_to(&mut std::io::Cursor::new(&mut jpg_bytes), image::ImageFormat::Jpeg)
        .unwrap();
    let mut jpeg = Jpeg::from_bytes(jpg_bytes.into()).unwrap();
    jpeg.segments_mut().insert(
        1,
        JpegSegment::new_with_contents(markers::APP1, minimal_exif_orientation(6).into()),
    );
    let mut out_bytes = Vec::new();
    jpeg.encoder().write_to(&mut out_bytes).unwrap();
    std::fs::write(&src, out_bytes).unwrap();

    let loaded = load_image(&src, WorkingColorSpace::Srgb).unwrap();
    assert_eq!(loaded.linear_rec2020.width, 4);
    assert_eq!(loaded.linear_rec2020.height, 8);
    let export = ExportParams {
        format: ExportFormat::Jpeg,
        jpeg_quality: 95,
        output_color_space: WorkingColorSpace::AdobeRgb,
        backend: ExportBackend::GpuF32,
    };
    save_image(&dst, &loaded.linear_rec2020, &export, &data_dir(), Some(&loaded.metadata)).unwrap();

    let saved_bytes = std::fs::read(&dst).unwrap();
    let exif = exif::Reader::new()
        .read_from_container(&mut std::io::Cursor::new(&saved_bytes))
        .expect("exported JPEG must preserve EXIF APP1");
    let orient = exif
        .get_field(exif::Tag::Orientation, exif::In::PRIMARY)
        .and_then(|f| f.value.get_uint(0));
    assert_eq!(orient, Some(1), "exported EXIF orientation must be reset to 1");

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_icc_classifier_does_not_misclassify_adobe_cmm_srgb() {
    let mut fake_srgb_by_adobe = vec![0u8; 64];
    fake_srgb_by_adobe[4..8].copy_from_slice(b"ADBE");
    fake_srgb_by_adobe[16..40].copy_from_slice(b"Adobe sRGB IEC61966-2.1 ");
    assert_eq!(
        spektrafilm_studio::io::classify_icc_profile(&fake_srgb_by_adobe),
        Some(WorkingColorSpace::Srgb)
    );
}

#[test]
fn test_raw_orientation_rotate90_swaps_dimensions_and_pixels() {
    let mut img = ImageBuf::new(4, 2);
    img.set(0, 0, [from_f64(0.9), from_f64(0.1), from_f64(0.2)]);
    let rotated = spektrafilm_studio::io::apply_raw_orientation(img, rawler::Orientation::Rotate90);
    assert_eq!(rotated.width, 2);
    assert_eq!(rotated.height, 4);
    // (0,0) rotated 90 CW lands at (width-1, 0) = (1, 0)
    let p = rotated.get(1, 0);
    assert!((p[0] as f64 - 0.9).abs() < 1e-6);
}

#[test]
fn test_rgba_png_and_16bit_png_tiff_full_res_and_inspect() {
    let base = std::env::temp_dir().join(format!("sf_io_formats_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();

    let src_png = base.join("ai_art.png");
    let rgba: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_fn(10, 8, |x, _| {
        if x < 5 {
            Rgba([255, 255, 255, 255])
        } else {
            Rgba([128, 64, 192, 128])
        }
    });
    rgba.save(&src_png).unwrap();

    let loaded = load_image(&src_png, WorkingColorSpace::Srgb).expect("load rgba png");
    assert_eq!(loaded.linear_rec2020.width, 10);
    assert_eq!(loaded.linear_rec2020.height, 8);
    let expected_px = loaded.linear_rec2020.get(7, 3);

    for (fname, fmt) in [
        ("out8.png", ExportFormat::Png8),
        ("out16.png", ExportFormat::Png16),
        ("out16.tif", ExportFormat::Tiff16),
    ] {
        let out = base.join(fname);
        let export = ExportParams {
            format: fmt,
            jpeg_quality: 95,
            output_color_space: WorkingColorSpace::AdobeRgb,
            backend: ExportBackend::GpuF32,
        };
        save_image(&out, &loaded.linear_rec2020, &export, &data_dir(), None).expect(fname);
        let check = load_image(&out, WorkingColorSpace::Srgb).expect("reload export");
        assert_eq!(check.linear_rec2020.width, 10);
        assert_eq!(check.linear_rec2020.height, 8);
        assert_eq!(
            check.metadata.detected_icc,
            Some(WorkingColorSpace::AdobeRgb),
            "ICC not detected for {fname}"
        );
        let got = check.linear_rec2020.get(7, 3);
        for c in 0..3 {
            assert!(
                (got[c] as f64 - expected_px[c] as f64).abs() < 0.02,
                "{fname} pixel mismatch ch {c}: got={} expected={}",
                got[c],
                expected_px[c]
            );
        }
    }

    let info = inspect_image(&src_png, WorkingColorSpace::Srgb).expect("inspect png");
    assert_eq!(info.width, 10);
    assert_eq!(info.height, 8);
    assert!(info.highlight_clip_pct >= 49.0, "clip={}", info.highlight_clip_pct);

    let _ = std::fs::remove_dir_all(&base);
}
