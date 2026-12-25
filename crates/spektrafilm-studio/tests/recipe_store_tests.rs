use spektrafilm_lut::{Lut3D, write_lumix_cube};
use spektrafilm_studio::{
    ExportFormat, LutPlacement, RECIPE_SCHEMA_VERSION, StudioRecipe, UserStore, WorkingColorSpace,
    WorkflowMode,
};

#[test]
fn test_recipe_defaults_and_schema_version_validation() {
    let r = StudioRecipe::default();
    assert_eq!(r.schema_version, RECIPE_SCHEMA_VERSION);
    assert_eq!(r.export.output_color_space, WorkingColorSpace::AdobeRgb);
    assert_eq!(r.export.jpeg_quality, 95);
    assert_eq!(r.export.format, ExportFormat::Jpeg);
    assert_eq!(r.lut.placement, LutPlacement::PostFilm);
    assert_eq!(r.mode, WorkflowMode::Spektrafilm);

    // Forward-compatible extra fields accepted
    let json = r#"{"schema_version":1,"name":"Test","unknown_future_field":123}"#;
    let parsed = StudioRecipe::from_json_str(json).expect("parse with extra field");
    assert_eq!(parsed.name, "Test");
    assert_eq!(parsed.export.output_color_space, WorkingColorSpace::AdobeRgb);

    // Unsupported future schema_version rejected cleanly
    let bad = r#"{"schema_version":99,"name":"Future"}"#;
    assert!(StudioRecipe::from_json_str(bad).is_err());
}

#[test]
fn test_user_store_lut_import_preset_and_zip_bundle_transfer() {
    let base = std::env::temp_dir().join(format!("sf_store_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let store_a = UserStore::new(base.join("device_a"));
    let store_b = UserStore::new(base.join("device_b"));

    let src_lut = base.join("my_lumix_look.cube");
    write_lumix_cube(&Lut3D::identity(5).with_title("My S9 Look"), Some("STD"), &src_lut)
        .expect("write test lut");

    let entry = store_a.import_lut(&src_lut).expect("import lut");
    assert!(store_a.resolve_lut(&entry.id).unwrap().exists());
    assert_eq!(store_a.list_luts().unwrap().len(), 1);

    let mut recipe = StudioRecipe::default();
    recipe.name = "S24 Analog Look".into();
    recipe.mode = WorkflowMode::LutPlusAnalogOptics;
    recipe.lut.lut_id = Some(entry.id.clone());
    recipe.lut.lut_name = Some(entry.display_name.clone());
    recipe.lut.strength = 0.8;

    let preset_path = store_a.save_preset(&recipe).expect("save preset");
    assert!(preset_path.exists());
    assert_eq!(store_a.list_presets().unwrap().len(), 1);

    // Bundle transfer to second clean device store
    let bundle_zip = base.join("transfer.sfpreset.zip");
    store_a
        .export_preset_bundle(&recipe, &bundle_zip)
        .expect("export bundle");
    let imported = store_b
        .import_preset_bundle(&bundle_zip)
        .expect("import bundle");
    assert_eq!(imported.name, "S24 Analog Look");
    let imported_lut_id = imported.lut.lut_id.as_deref().expect("lut_id preserved");
    assert!(store_b.resolve_lut(imported_lut_id).unwrap().exists());

    // Missing LUT returns clear error naming the missing id
    let err = store_b.resolve_lut("missing_xyz").unwrap_err().to_string();
    assert!(err.contains("missing_xyz"), "unexpected err: {err}");

    let _ = std::fs::remove_dir_all(&base);
}
