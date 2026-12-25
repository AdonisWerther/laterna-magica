use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use image::{ImageBuffer, Rgb};
use serde_json::Value;

fn bin_path() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_spektrafilm"))
}

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("data")
}

fn make_test_png(path: &PathBuf, w: u32, h: u32) {
    let img: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(w, h, |x, y| {
        Rgb([
            ((x * 11) % 240) as u8,
            ((y * 13) % 240) as u8,
            (((x + y) * 7) % 240) as u8,
        ])
    });
    img.save(path).unwrap();
}

#[test]
fn test_cli_inspect_and_render_json() {
    let base = std::env::temp_dir().join(format!("sf_cli_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();

    let src = base.join("input.png");
    let dst = base.join("output.jpg");
    let recipe_path = base.join("recipe.sfrecipe.json");
    make_test_png(&src, 24, 16);

    let recipe = r#"{
        "schema_version": 1,
        "name": "CLI Portra Test",
        "mode": "spektrafilm",
        "film_profile": "kodak_portra_400",
        "runtime": {
            "film_render": {
                "grain": { "active": false },
                "halation": { "active": false }
            }
        },
        "export": {
            "format": "jpeg",
            "jpeg_quality": 95,
            "output_color_space": "adobe_rgb",
            "backend": "cpu_f64"
        }
    }"#;
    std::fs::write(&recipe_path, recipe).unwrap();

    let inspect_out = Command::new(bin_path())
        .args([
            "inspect",
            src.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run inspect");
    assert!(
        inspect_out.status.success(),
        "inspect failed: {}",
        String::from_utf8_lossy(&inspect_out.stderr)
    );
    let inspect_json: Value = serde_json::from_slice(&inspect_out.stdout).expect("valid inspect json");
    assert_eq!(inspect_json["width"], 24);
    assert_eq!(inspect_json["height"], 16);

    let render_out = Command::new(bin_path())
        .args([
            "render",
            "--input",
            src.to_str().unwrap(),
            "--output",
            dst.to_str().unwrap(),
            "--recipe",
            recipe_path.to_str().unwrap(),
            "--data-dir",
            data_dir().to_str().unwrap(),
            "--user-dir",
            base.join("user").to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run render");
    assert!(
        render_out.status.success(),
        "render failed: {}",
        String::from_utf8_lossy(&render_out.stderr)
    );
    let render_json: Value = serde_json::from_slice(&render_out.stdout).expect("valid render json");
    assert_eq!(render_json["output_width"], 24);
    assert_eq!(render_json["output_height"], 16);
    assert!(dst.exists());

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_mcp_stdio_tools_and_security_guards() {
    let base = std::env::temp_dir().join(format!("sf_mcp_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let allowed = base.join("allowed");
    let outside = base.join("outside.png");
    std::fs::create_dir_all(&allowed).unwrap();
    let inside = allowed.join("photo.png");
    let preview = allowed.join("preview.jpg");
    make_test_png(&inside, 32, 20);
    make_test_png(&outside, 16, 16);
    let orig_bytes = std::fs::read(&inside).unwrap();

    let mut child = Command::new(bin_path())
        .args([
            "mcp",
            "--data-dir",
            data_dir().to_str().unwrap(),
            "--user-dir",
            base.join("user").to_str().unwrap(),
            "--allowed-dir",
            allowed.to_str().unwrap(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn mcp");

    {
        let stdin = child.stdin.as_mut().unwrap();
        let reqs = [
            serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
            serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
            serde_json::json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_profiles","arguments":{}}}),
            serde_json::json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"inspect_image","arguments":{"path": allowed.join("..").join("outside.png").to_str().unwrap()}}}),
            serde_json::json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"render_full","arguments":{"input": inside.to_str().unwrap(), "output": inside.to_str().unwrap(), "overwrite": false}}}),
            serde_json::json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"render_preview","arguments":{"input": inside.to_str().unwrap(), "output": preview.to_str().unwrap(), "max_dim": 16, "recipe": {"schema_version":1,"name":"Preview","mode":"lut_plus_analog_optics","runtime":{"film_render":{"grain":{"active":false},"halation":{"active":false}}},"export":{"backend":"cpu_f64"}}}}}),
        ];
        for r in reqs {
            writeln!(stdin, "{}", r).unwrap();
        }
    }

    let output = child.wait_with_output().expect("wait mcp");
    assert!(
        output.status.success(),
        "mcp exited non-zero: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    let resps: Vec<Value> = stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("valid jsonrpc response"))
        .collect();
    assert_eq!(resps.len(), 6, "got responses: {stdout}");

    // id 2: tools/list includes all 7 MCP tools
    let tools = resps[1]["result"]["tools"].as_array().unwrap();
    let tool_names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    for expected in [
        "list_profiles",
        "inspect_image",
        "render_preview",
        "render_full",
        "batch_render",
        "save_preset",
        "export_lumix_lut",
    ] {
        assert!(tool_names.contains(&expected), "missing MCP tool {expected}");
    }

    // id 4: path traversal outside --allowed-dir must return isError: true
    assert_eq!(resps[3]["result"]["isError"], true);

    // id 5: overwriting input with overwrite=false must return isError: true and leave original intact
    assert_eq!(resps[4]["result"]["isError"], true);
    assert_eq!(std::fs::read(&inside).unwrap(), orig_bytes);

    // id 6: render_preview succeeded and created resized preview
    assert_ne!(resps[5]["result"]["isError"], true, "preview failed: {}", resps[5]);
    assert!(preview.exists());

    // Regression tests (C3, I2, I3): preset traversal, lut_id sandbox bypass, PNG extension inference, overwrite guard
    let secret_lut = base.join("outside_secret.cube");
    std::fs::write(&secret_lut, "LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n").unwrap();
    let out_png = allowed.join("rendered.png");
    let existing_lut = allowed.join("existing.cube");
    std::fs::write(&existing_lut, "KEEP_ME").unwrap();

    let mut child2 = Command::new(bin_path())
        .args([
            "mcp",
            "--data-dir",
            data_dir().to_str().unwrap(),
            "--user-dir",
            base.join("user").to_str().unwrap(),
            "--allowed-dir",
            allowed.to_str().unwrap(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn mcp 2");
    {
        let stdin = child2.stdin.as_mut().unwrap();
        let reqs = [
            // C3a: preset path traversal
            serde_json::json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"render_preview","arguments":{"input": inside.to_str().unwrap(), "output": allowed.join("p1.jpg").to_str().unwrap(), "preset": "../../outside"}}}),
            // C3b: recipe.lut.lut_id outside --allowed-dir
            serde_json::json!({"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"render_preview","arguments":{"input": inside.to_str().unwrap(), "output": allowed.join("p2.jpg").to_str().unwrap(), "recipe": {"schema_version":1,"mode":"lut_plus_analog_optics","lut":{"lut_id": secret_lut.to_str().unwrap()}}}}}),
            // I3a: render_preview default overwrite=false must NOT overwrite existing file
            serde_json::json!({"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"render_preview","arguments":{"input": inside.to_str().unwrap(), "output": preview.to_str().unwrap()}}}),
            // I3b: export_lumix_lut default overwrite=false must NOT overwrite existing file
            serde_json::json!({"jsonrpc":"2.0","id":13,"method":"tools/call","params":{"name":"export_lumix_lut","arguments":{"output": existing_lut.to_str().unwrap(), "size": 5}}}),
            // I2: output ending in .png writes valid PNG signature bytes
            serde_json::json!({"jsonrpc":"2.0","id":14,"method":"tools/call","params":{"name":"render_full","arguments":{"input": inside.to_str().unwrap(), "output": out_png.to_str().unwrap(), "recipe": {"schema_version":1,"mode":"lut_plus_analog_optics","runtime":{"film_render":{"grain":{"active":false},"halation":{"active":false}}},"export":{"backend":"cpu_f64"}}}}}),
        ];
        for r in reqs {
            writeln!(stdin, "{}", r).unwrap();
        }
    }
    let out2 = child2.wait_with_output().expect("wait mcp 2");
    assert!(out2.status.success());
    let resps2: Vec<Value> = String::from_utf8(out2.stdout)
        .unwrap()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(resps2.len(), 5);
    assert_eq!(resps2[0]["result"]["isError"], true, "preset traversal must fail");
    assert_eq!(resps2[1]["result"]["isError"], true, "lut_id outside allowed-dir must fail");
    assert_eq!(resps2[2]["result"]["isError"], true, "render_preview must not silently overwrite");
    assert_eq!(resps2[3]["result"]["isError"], true, "export_lumix_lut must not silently overwrite");
    assert_eq!(std::fs::read_to_string(&existing_lut).unwrap(), "KEEP_ME");
    assert_ne!(resps2[4]["result"]["isError"], true, "png render failed: {}", resps2[4]);
    let png_magic = std::fs::read(&out_png).unwrap();
    assert_eq!(&png_magic[0..8], b"\x89PNG\r\n\x1a\n", "output .png must contain real PNG bytes");

    let _ = std::fs::remove_dir_all(&base);
}
