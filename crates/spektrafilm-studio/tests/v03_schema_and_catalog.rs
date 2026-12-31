use spektrafilm_studio::{
    BokehStyle, DefectPolarity, DepthSource, FullFrameCoord, LightLeakEdge, StudioRecipe,
    bokeh_presets, ca_presets, light_leak_presets, scratch_presets, starter_looks,
};

#[test]
fn test_legacy_v02_recipe_deserializes_with_inactive_v03_fx() {
    let legacy_json = r#"{
        "schema_version": 1,
        "name": "Legacy Portra Look",
        "film_profile": "kodak_portra_400"
    }"#;

    let rec = StudioRecipe::from_json_str(legacy_json).expect("v0.2 JSON must parse cleanly");
    assert!(!rec.vintage_bokeh.active);
    assert_eq!(rec.vintage_bokeh.style, BokehStyle::HeliosSwirl);
    assert_eq!(rec.vintage_bokeh.depth_source, DepthSource::RadialZone);
    assert!(!rec.vintage_bokeh.invert_depth);
    assert!(!rec.chromatic_aberration.active);
    assert!(!rec.analog_defects.light_leaks.active);
    assert_eq!(rec.analog_defects.light_leaks.edge, LightLeakEdge::Right);
    assert!(!rec.analog_defects.scratches.active);
    assert_eq!(rec.analog_defects.scratches.polarity, DefectPolarity::Auto);

    let coord = FullFrameCoord::full(6000, 4000);
    assert_eq!(coord.full_width, 6000);
    assert_eq!(coord.full_height, 4000);
    assert_eq!(coord.origin_x, 0);
    assert_eq!(coord.origin_y, 0);

    let pretty = rec.to_json_pretty().expect("serialize");
    let roundtrip = StudioRecipe::from_json_str(&pretty).expect("roundtrip");
    assert_eq!(roundtrip.name, "Legacy Portra Look");
    assert!(!roundtrip.vintage_bokeh.active);
}

#[test]
fn test_v03_catalog_presets_and_starter_looks() {
    let bokehs = bokeh_presets();
    let cas = ca_presets();
    let leaks = light_leak_presets();
    let scratches = scratch_presets();
    let looks = starter_looks();

    assert_eq!(bokehs.len(), 6);
    assert_eq!(bokehs[0].id, "off");
    assert!(!bokehs[0].params.active);
    assert_eq!(cas.len(), 5);
    assert_eq!(leaks.len(), 14);
    assert_eq!(scratches.len(), 5);
    assert_eq!(looks.len(), 16);

    for p in &bokehs {
        let mut r = StudioRecipe::default();
        p.apply_to_recipe(&mut r);
        assert_eq!(
            r.vintage_bokeh.active,
            p.id != "off",
            "bokeh preset {} active state mismatch",
            p.id
        );
        r.validate().expect("valid recipe");
    }

    // Switching Helios -> Trioplan -> Off must overwrite previous preset parameters cleanly
    let mut rec = StudioRecipe::default();
    rec.vintage_bokeh.focus_x = 0.33;
    rec.vintage_bokeh.focus_y = 0.67;
    let helios = bokehs.iter().find(|p| p.id == "helios_44_2").unwrap();
    let trio = bokehs.iter().find(|p| p.id == "trioplan_100").unwrap();
    let off = bokehs.iter().find(|p| p.id == "off").unwrap();

    helios.apply_to_recipe(&mut rec);
    assert!(rec.vintage_bokeh.active);
    assert_eq!(rec.vintage_bokeh.style, BokehStyle::HeliosSwirl);
    assert!((rec.vintage_bokeh.swirl_amount - 0.85).abs() < 1e-4);

    trio.apply_to_recipe(&mut rec);
    assert!(rec.vintage_bokeh.active);
    assert_eq!(rec.vintage_bokeh.style, BokehStyle::SoapBubble);
    assert!((rec.vintage_bokeh.ring_strength - 0.92).abs() < 1e-4);
    assert!((rec.vintage_bokeh.swirl_amount - 0.35).abs() < 1e-4);
    assert!((rec.vintage_bokeh.focus_x - 0.33).abs() < 1e-4);
    assert!((rec.vintage_bokeh.focus_y - 0.67).abs() < 1e-4);

    off.apply_to_recipe(&mut rec);
    assert!(!rec.vintage_bokeh.active);
    assert!((rec.vintage_bokeh.focus_x - 0.33).abs() < 1e-4);
    for p in &cas {
        let mut r = StudioRecipe::default();
        p.apply_to_recipe(&mut r);
        assert_eq!(r.chromatic_aberration.active, p.id != "neutral");
        r.validate().expect("valid recipe");
    }
    for p in &leaks {
        let mut r = StudioRecipe::default();
        p.apply_to_recipe(&mut r);
        assert_eq!(r.analog_defects.light_leaks.active, p.id != "off");
        r.validate().expect("valid recipe");
    }
    for p in &scratches {
        let mut r = StudioRecipe::default();
        p.apply_to_recipe(&mut r);
        assert_eq!(r.analog_defects.scratches.active, p.id != "off");
        r.validate().expect("valid recipe");
    }
    for look in &looks {
        look.recipe.validate().expect("starter look valid");
    }
}
