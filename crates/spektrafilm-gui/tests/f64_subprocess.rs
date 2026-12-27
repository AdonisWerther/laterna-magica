use std::path::PathBuf;
use std::process::{Command, Stdio};

use spektrafilm_studio::{ExportBackend, StudioRecipe, starter_looks};

#[test]
fn test_f64_subprocess_parses_all_real_studio_recipes_and_renders() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let f64_bin = repo_root.join("dist").join("LaternaMagica-win64").join("spektrafilm-f64.exe");
    if !f64_bin.is_file() {
        eprintln!("skipping f64 subprocess test: {} not built yet", f64_bin.display());
        return;
    }

    let tmp_dir = std::env::temp_dir().join(format!("laterna_f64_subproc_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp_dir);
    let in_png = tmp_dir.join("in.png");
    let img = image::RgbImage::from_fn(48, 36, |x, y| {
        image::Rgb([(x * 5) as u8, (y * 6) as u8, 128])
    });
    img.save(&in_png).expect("save test png");

    let data_dir = repo_root.join("dist").join("LaternaMagica-win64").join("data");
    let user_dir = repo_root.join("dist").join("LaternaMagica-win64").join("user");

    let mut matched_rec = StudioRecipe::default();
    matched_rec.reference_grade.active = true;
    matched_rec.reference_grade.strength = 0.60;
    matched_rec.reference_grade.reference_name = "reala_test.jpg".to_string();
    matched_rec.reference_grade.shadow_tint = [-0.01, -0.01];
    matched_rec.reference_grade.highlight_tint = [0.015, 0.02];

    let mut recipes: Vec<(&str, StudioRecipe)> = vec![
        ("default", StudioRecipe::default()),
        ("neutral_original", StudioRecipe::neutral_original()),
        ("reference_grade_active", matched_rec),
    ];
    for look in starter_looks() {
        recipes.push((Box::leak(look.id.into_boxed_str()), look.recipe));
    }

    for (name, mut rec) in recipes {
        rec.export.backend = ExportBackend::CpuF64;
        let rec_path = tmp_dir.join(format!("rec_{name}.sfrecipe.json"));
        let out_path = tmp_dir.join(format!("out_{name}.jpg"));
        std::fs::write(&rec_path, rec.to_json_pretty().expect("serialize recipe"))
            .expect("write recipe");

        let output = Command::new(&f64_bin)
            .args([
                "render",
                "--input",
                in_png.to_str().unwrap(),
                "--output",
                out_path.to_str().unwrap(),
                "--recipe",
                rec_path.to_str().unwrap(),
                "--backend",
                "cpu-f64",
                "--data-dir",
                data_dir.to_str().unwrap(),
                "--user-dir",
                user_dir.to_str().unwrap(),
                "--overwrite",
                "--json",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .expect("spawn spektrafilm-f64.exe");

        assert!(
            output.status.success(),
            "spektrafilm-f64 failed for recipe '{name}' ({}):\nSTDOUT:\n{}\nSTDERR:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(out_path.is_file(), "output missing for recipe '{name}'");
    }

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
