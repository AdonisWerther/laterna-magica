use spektrafilm_lut::{
    LumixPhotoStyle, Lut3D, LutColorSpace, sanitize_lumix_filename, write_lumix_cube,
};
use spektrafilm_math::image::ImageBuf;

#[test]
fn test_cube_bom_crlf_lumix_header_and_tetrahedral_identity() {
    let cube = "\u{feff}TITLE \"S9 Portra\"\r\n#LUMIXPHOTOSTYLE VLOG\r\n# extra comment\r\nLUT_3D_SIZE 2\r\nDOMAIN_MIN 0 0 0\r\nDOMAIN_MAX 1 1 1\r\n\r\n0 0 0\r\n1 0 0\r\n0 1 0\r\n1 1 0\r\n0 0 1\r\n1 0 1\r\n0 1 1\r\n1 1 1\r\n";
    let lut = Lut3D::from_cube_str(cube).expect("parse .cube");
    assert_eq!(lut.size, 2);
    assert_eq!(lut.title.as_deref(), Some("S9 Portra"));
    assert_eq!(lut.photostyle, Some(LumixPhotoStyle::VLog));
    assert_eq!(lut.detected_color_space(), LutColorSpace::VLog);

    let out = lut.sample_tetrahedral([0.3, 0.6, 0.9]);
    for (got, want) in out.iter().zip([0.3_f32, 0.6, 0.9]) {
        assert!((got - want).abs() < 1e-5, "got={got} want={want}");
    }

    // HDR / negative out-of-range pixel clamps cleanly without NaN
    let hdr = lut.sample_tetrahedral([-0.5, 2.5, 0.5]);
    assert_eq!(hdr, [0.0, 1.0, 0.5]);
}

#[test]
fn test_cube_1d_promoted_and_applied_with_strength() {
    let cube_1d = "TITLE \"Warm 1D\"\nLUT_1D_SIZE 2\n0.0 0.0 0.0\n1.0 0.8 0.6\n";
    let lut = Lut3D::from_cube_str(cube_1d).expect("parse 1D .cube");
    let img = ImageBuf::from_data(1, 1, vec![0.5, 0.5, 0.5]);
    let full = lut.apply_encoded_image(&img, 1.0);
    let half = lut.apply_encoded_image(&img, 0.5);
    assert!((full.get(0, 0)[0] as f32 - 0.5).abs() < 1e-4);
    assert!((full.get(0, 0)[1] as f32 - 0.4).abs() < 1e-4);
    assert!((full.get(0, 0)[2] as f32 - 0.3).abs() < 1e-4);
    assert!((half.get(0, 0)[2] as f32 - 0.4).abs() < 1e-4);
}

#[test]
fn test_vlt_17_point_parse_and_sample() {
    let mut lines = vec![
        "VLT".to_string(),
        "LUT_3D_SIZE 17".to_string(),
        "LUT_3D_INPUT_RANGE 0.0 1.0".to_string(),
    ];
    for b in 0..17 {
        for g in 0..17 {
            for r in 0..17 {
                let rv = (r as f32 / 16.0 * 4095.0).round() as u32;
                let gv = (g as f32 / 16.0 * 4095.0).round() as u32;
                let bv = (b as f32 / 16.0 * 4095.0).round() as u32;
                lines.push(format!("{rv} {gv} {bv}"));
            }
        }
    }
    let lut = Lut3D::from_vlt_str(&lines.join("\n")).expect("parse .vlt");
    assert_eq!(lut.size, 17);
    let out = lut.sample_tetrahedral([0.5, 0.25, 0.75]);
    for (got, want) in out.iter().zip([0.5_f32, 0.25, 0.75]) {
        assert!((got - want).abs() < 1e-3, "got={got} want={want}");
    }
}

#[test]
fn test_lumix_filename_sanitization_and_export_format() {
    let long_unicode = format!("ÄÖÜ_Kodak Portra 400 ✨ {}", "x".repeat(120));
    let clean = sanitize_lumix_filename(&long_unicode);
    assert!(clean.is_ascii());
    assert!(clean.len() <= 95);
    assert!(!clean.contains(' '));

    let tmp = std::env::temp_dir().join("test_lumix_s9_export.cube");
    let id = Lut3D::identity(5).with_title("Portra 400 S9");
    write_lumix_cube(&id, Some("VLOG"), &tmp).expect("write lumix cube");
    let text = std::fs::read_to_string(&tmp).unwrap();
    let _ = std::fs::remove_file(&tmp);
    assert!(text.starts_with("TITLE \"Portra 400 S9\"\n#LUMIXPHOTOSTYLE VLOG\nLUT_3D_SIZE 5\nDOMAIN_MIN 0.000000 0.000000 0.000000\nDOMAIN_MAX 1.000000 1.000000 1.000000\n\n"));
    let parsed = Lut3D::from_cube_str(&text).expect("re-parse written cube");
    assert_eq!(parsed.size, 5);
    assert_eq!(parsed.photostyle, Some(LumixPhotoStyle::VLog));
}
