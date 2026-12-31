use std::io::{self, BufRead, Write};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use spektrafilm_lut::LutColorSpace;
use spektrafilm_studio::{
    DepthMapBuf, ExportBackend, ReferenceMatchOptions, ReferenceTransferControls, StudioEngine,
    StudioRecipe, UserStore, WorkingColorSpace, analyze_reference_image, compose_matched_recipe,
    inspect_image, is_raw_extension, load_image, match_reference_look,
};

const MCP_PROTOCOL_VERSION: &str = "2024-11-05";

pub fn run_mcp_stdio(
    data_dir: &Path,
    user_store: &UserStore,
    allowed_dirs: &[PathBuf],
) -> Result<()> {
    let engine = StudioEngine::new(data_dir)?;
    let canonical_allowed: Vec<PathBuf> = allowed_dirs
        .iter()
        .map(|d| {
            d.canonicalize()
                .with_context(|| format!("invalid --allowed-dir '{}'", d.display()))
        })
        .collect::<Result<Vec<_>>>()?;

    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();

    for line_res in stdin.lock().lines() {
        let line = line_res?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                });
                writeln!(stdout, "{err_resp}")?;
                stdout.flush()?;
                continue;
            }
        };

        let id = req.get("id").cloned();
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

        // JSON-RPC notifications (no id) require no response
        if id.is_none() {
            continue;
        }
        let id = id.unwrap();

        let response = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": MCP_PROTOCOL_VERSION,
                    "capabilities": { "tools": {} },
                    "serverInfo": {
                        "name": "spektrafilm-studio",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            }),
            "ping" => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": { "tools": tool_definitions() }
            }),
            "tools/call" => {
                let tool_name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
                let args = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                match dispatch_tool(tool_name, &args, &engine, user_store, &canonical_allowed) {
                    Ok(payload) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{
                                "type": "text",
                                "text": serde_json::to_string_pretty(&payload)?
                            }],
                            "isError": false
                        }
                    }),
                    Err(err) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{
                                "type": "text",
                                "text": format!("{err:#}")
                            }],
                            "isError": true
                        }
                    }),
                }
            }
            other => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("Method not found: {other}") }
            }),
        };

        writeln!(stdout, "{response}")?;
        stdout.flush()?;
    }

    Ok(())
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "list_profiles",
            "description": "List all available Spektrafilm film stocks, print papers, saved user presets, and imported Lumix .cube/.vlt LUTs.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "inspect_image",
            "description": "Inspect an image (RAW, JPG, PNG, TIFF): resolution, format, embedded ICC profile (Adobe RGB / sRGB), EXIF camera info, and exposure/clipping statistics.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "fallback_color_space": { "type": "string", "enum": ["adobe_rgb", "srgb"] }
                },
                "required": ["path"]
            }
        },
        {
            "name": "render_preview",
            "description": "Render a fast resized preview image (default max_dim=1024) with a StudioRecipe JSON so an AI agent can visually inspect and iterate on the look.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string" },
                    "output": { "type": "string" },
                    "max_dim": { "type": "integer", "default": 1024 },
                    "depth_map": { "type": "string", "description": "Optional grayscale depth map image path for Vintage Bokeh external_map mode." },
                    "second_exposure_path": { "type": "string", "description": "Optional second exposure image path for physically accurate Double Exposure." },
                    "recipe": { "type": "object" },
                    "preset": { "type": "string" },
                    "overwrite": { "type": "boolean", "default": false }
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "render_full",
            "description": "Render an image at 100% original resolution with embedded Adobe RGB or sRGB ICC profile. Never overwrites existing files unless overwrite=true.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string" },
                    "output": { "type": "string" },
                    "depth_map": { "type": "string", "description": "Optional grayscale depth map image path for Vintage Bokeh external_map mode." },
                    "second_exposure_path": { "type": "string", "description": "Optional second exposure image path for physically accurate Double Exposure." },
                    "recipe": { "type": "object" },
                    "preset": { "type": "string" },
                    "backend": { "type": "string", "enum": ["gpu_f32", "cpu_f64"] },
                    "overwrite": { "type": "boolean", "default": false }
                },
                "required": ["input", "output"]
            }
        },
        {
            "name": "batch_render",
            "description": "Apply a StudioRecipe or saved preset to all supported images (RAW/JPG/PNG/TIFF) in an input directory at 100% original resolution.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input_dir": { "type": "string" },
                    "output_dir": { "type": "string" },
                    "recipe": { "type": "object" },
                    "preset": { "type": "string" },
                    "overwrite": { "type": "boolean", "default": false }
                },
                "required": ["input_dir", "output_dir"]
            }
        },
        {
            "name": "save_preset",
            "description": "Save a StudioRecipe into the shared portable user preset library so it immediately appears in Spektrafilm Studio GUI and Android exports.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "recipe": { "type": "object" }
                },
                "required": ["recipe"]
            }
        },
        {
            "name": "export_lumix_lut",
            "description": "Bake a StudioRecipe's color transform into a Lumix S9 / LUMIX Lab-compatible 33-point .cube 3D LUT.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "recipe": { "type": "object" },
                    "preset": { "type": "string" },
                    "input_space": { "type": "string", "enum": ["vlog", "srgb", "adobe_rgb"], "default": "vlog" },
                    "size": { "type": "integer", "default": 33 },
                    "output": { "type": "string" },
                    "overwrite": { "type": "boolean", "default": false }
                },
                "required": ["output"]
            }
        },
        {
            "name": "match_analog_reference",
            "description": "Analyze an analog reference photograph offline, return Top-3 matching Spektrafilm film recipes plus a portable OKLab residual color grade, and optionally save a recipe JSON, Lumix S9 .cube LUT, or rendered target photo.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "reference": { "type": "string" },
                    "input": { "type": "string" },
                    "color_fidelity": { "type": "number", "default": 0.45 },
                    "softness": { "type": "number", "default": 1.0 },
                    "grain_halation": { "type": "number", "default": 1.0 },
                    "candidate": { "type": "integer", "default": 1 },
                    "out_recipe": { "type": "string" },
                    "out_lut": { "type": "string" },
                    "lut_input_space": { "type": "string", "enum": ["vlog", "srgb", "adobe_rgb"], "default": "srgb" },
                    "render_out": { "type": "string" },
                    "overwrite": { "type": "boolean", "default": false }
                },
                "required": ["reference"]
            }
        }
    ])
}

fn dispatch_tool(
    name: &str,
    args: &Value,
    engine: &StudioEngine,
    store: &UserStore,
    allowed_dirs: &[PathBuf],
) -> Result<Value> {
    match name {
        "list_profiles" => Ok(json!({
            "films": engine.list_film_profiles()?,
            "papers": engine.list_print_profiles()?,
            "presets": store.list_presets()?,
            "luts": store.list_luts()?,
            "gpu_available": engine.has_gpu(),
        })),
        "inspect_image" => {
            let p = req_path(args, "path")?;
            enforce_allowed_existing(&p, allowed_dirs)?;
            let fallback = parse_color_space_opt(args.get("fallback_color_space"))
                .unwrap_or(WorkingColorSpace::AdobeRgb);
            let info = inspect_image(&p, fallback)?;
            Ok(serde_json::to_value(info)?)
        }
        "render_preview" => {
            let input = req_path(args, "input")?;
            let output = req_path(args, "output")?;
            enforce_allowed_existing(&input, allowed_dirs)?;
            enforce_allowed_output(&output, allowed_dirs)?;
            let mut recipe = resolve_recipe_arg(args, store)?;
            validate_recipe_lut_access(&recipe, allowed_dirs)?;
            recipe.export.format =
                spektrafilm_studio::engine::infer_export_format(&output, recipe.export.format);
            let max_dim = args
                .get("max_dim")
                .and_then(|v| v.as_u64())
                .unwrap_or(1024) as u32;
            let overwrite = args
                .get("overwrite")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let depth_map = match args.get("depth_map").and_then(|v| v.as_str()) {
                Some(dp) if !dp.trim().is_empty() => {
                    let dp_path = PathBuf::from(dp);
                    enforce_allowed_existing(&dp_path, allowed_dirs)?;
                    Some(DepthMapBuf::from_image_file(&dp_path)?)
                }
                _ => None,
            };
            let second_exposure_path = match args.get("second_exposure_path").and_then(|v| v.as_str()) {
                Some(sp) if !sp.trim().is_empty() => {
                    let sp_path = PathBuf::from(sp);
                    enforce_allowed_existing(&sp_path, allowed_dirs)?;
                    Some(sp_path)
                }
                _ => None,
            };
            let summary = engine.render_file_to_file_with_context(
                &input,
                &output,
                &recipe,
                store,
                Some(max_dim.max(16)),
                None,
                overwrite,
                depth_map.as_ref(),
                second_exposure_path.as_deref(),
            )?;
            Ok(serde_json::to_value(summary)?)
        }
        "render_full" => {
            let input = req_path(args, "input")?;
            let output = req_path(args, "output")?;
            enforce_allowed_existing(&input, allowed_dirs)?;
            enforce_allowed_output(&output, allowed_dirs)?;
            let mut recipe = resolve_recipe_arg(args, store)?;
            validate_recipe_lut_access(&recipe, allowed_dirs)?;
            recipe.export.format =
                spektrafilm_studio::engine::infer_export_format(&output, recipe.export.format);
            let overwrite = args
                .get("overwrite")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let backend = match args.get("backend").and_then(|v| v.as_str()) {
                Some("gpu_f32") | Some("gpu") => Some(ExportBackend::GpuF32),
                Some("cpu_f64") | Some("cpu") => Some(ExportBackend::CpuF64),
                _ => None,
            };
            let depth_map = match args.get("depth_map").and_then(|v| v.as_str()) {
                Some(dp) if !dp.trim().is_empty() => {
                    let dp_path = PathBuf::from(dp);
                    enforce_allowed_existing(&dp_path, allowed_dirs)?;
                    Some(DepthMapBuf::from_image_file(&dp_path)?)
                }
                _ => None,
            };
            let second_exposure_path = match args.get("second_exposure_path").and_then(|v| v.as_str()) {
                Some(sp) if !sp.trim().is_empty() => {
                    let sp_path = PathBuf::from(sp);
                    enforce_allowed_existing(&sp_path, allowed_dirs)?;
                    Some(sp_path)
                }
                _ => None,
            };
            let summary = engine.render_file_to_file_with_context(
                &input,
                &output,
                &recipe,
                store,
                None,
                backend,
                overwrite,
                depth_map.as_ref(),
                second_exposure_path.as_deref(),
            )?;
            Ok(serde_json::to_value(summary)?)
        }
        "batch_render" => {
            let input_dir = req_path(args, "input_dir")?;
            let output_dir = req_path(args, "output_dir")?;
            enforce_allowed_existing(&input_dir, allowed_dirs)?;
            enforce_allowed_output(&output_dir, allowed_dirs)?;
            let recipe = resolve_recipe_arg(args, store)?;
            validate_recipe_lut_access(&recipe, allowed_dirs)?;
            let overwrite = args
                .get("overwrite")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let summaries = run_batch_dir(engine, store, &input_dir, &output_dir, &recipe, overwrite)?;
            Ok(json!({ "count": summaries.len(), "items": summaries }))
        }
        "save_preset" => {
            let val = args
                .get("recipe")
                .ok_or_else(|| anyhow::anyhow!("missing required 'recipe' object"))?;
            let recipe = StudioRecipe::from_json_str(&val.to_string())?;
            validate_recipe_lut_access(&recipe, allowed_dirs)?;
            let path = store.save_preset(&recipe)?;
            Ok(json!({ "saved_path": path.display().to_string(), "name": recipe.name }))
        }
        "export_lumix_lut" => {
            let output = req_path(args, "output")?;
            enforce_allowed_output(&output, allowed_dirs)?;
            let overwrite = args
                .get("overwrite")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if output.exists() && !overwrite {
                bail!(
                    "refusing to overwrite existing LUT '{}' (pass overwrite=true to allow)",
                    output.display()
                );
            }
            let recipe = resolve_recipe_arg(args, store)?;
            validate_recipe_lut_access(&recipe, allowed_dirs)?;
            let size = args.get("size").and_then(|v| v.as_u64()).unwrap_or(33) as usize;
            let space = match args
                .get("input_space")
                .and_then(|v| v.as_str())
                .unwrap_or("vlog")
            {
                "srgb" | "std" | "standard" => LutColorSpace::Srgb,
                "adobe_rgb" | "adobe-rgb" => LutColorSpace::AdobeRgb,
                _ => LutColorSpace::VLog,
            };
            engine.bake_lumix_lut(&recipe, store, space, size, &output)?;
            Ok(json!({
                "output_path": output.display().to_string(),
                "size": size,
                "input_space": space
            }))
        }
        "match_analog_reference" => {
            let reference = req_path(args, "reference")?;
            enforce_allowed_existing(&reference, allowed_dirs)?;
            let input = args
                .get("input")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from);
            if let Some(ref inp) = input {
                enforce_allowed_existing(inp, allowed_dirs)?;
            }
            let out_recipe = args
                .get("out_recipe")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from);
            let out_lut = args
                .get("out_lut")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from);
            let render_out = args
                .get("render_out")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from);
            let overwrite = args
                .get("overwrite")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            for p in [&out_recipe, &out_lut, &render_out].into_iter().flatten() {
                enforce_allowed_output(p, allowed_dirs)?;
                if p.exists() && !overwrite {
                    bail!(
                        "refusing to overwrite existing output '{}' (pass overwrite=true to allow)",
                        p.display()
                    );
                }
            }
            if render_out.is_some() && input.is_none() {
                bail!("'render_out' requires 'input' target photo path");
            }

            let color_fidelity = args
                .get("color_fidelity")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.45) as f32;
            let softness = args
                .get("softness")
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0) as f32;
            let grain_halation = args
                .get("grain_halation")
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0) as f32;
            let candidate_rank = args
                .get("candidate")
                .and_then(|v| v.as_u64())
                .unwrap_or(1) as usize;
            let controls = ReferenceTransferControls {
                color_fidelity: color_fidelity.clamp(0.0, 1.0),
                apply_softness: softness > 0.001,
                softness_amount: softness.clamp(0.0, 1.5),
                apply_grain_halation: grain_halation > 0.001,
                grain_halation_amount: grain_halation.clamp(0.0, 1.5),
            };

            let ref_loaded = load_image(&reference, WorkingColorSpace::Srgb)?;
            let ref_name = reference
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("reference")
                .to_string();
            let ref_sig = analyze_reference_image(&ref_loaded.linear_rec2020, &ref_name);
            drop(ref_loaded);

            let target_loaded = match input {
                Some(ref p) => Some(load_image(p, WorkingColorSpace::AdobeRgb)?),
                None => None,
            };
            let report = match_reference_look(
                engine,
                store,
                &ref_sig,
                target_loaded.as_ref().map(|t| &t.linear_rec2020),
                &ReferenceMatchOptions::default(),
            )?;
            if report.candidates.is_empty() {
                bail!("no matching film candidates found");
            }
            let idx = candidate_rank
                .saturating_sub(1)
                .min(report.candidates.len() - 1);
            let chosen = &report.candidates[idx];
            let composed =
                compose_matched_recipe(chosen, &controls, &StudioRecipe::neutral_original());

            if let Some(ref p) = out_recipe {
                if let Some(parent) = p.parent() {
                    if !parent.as_os_str().is_empty() {
                        std::fs::create_dir_all(parent)?;
                    }
                }
                std::fs::write(p, composed.to_json_pretty()?)?;
            }
            if let Some(ref p) = out_lut {
                let space = match args
                    .get("lut_input_space")
                    .and_then(|v| v.as_str())
                    .unwrap_or("srgb")
                {
                    "vlog" | "v-log" => LutColorSpace::VLog,
                    "adobe_rgb" | "adobe-rgb" => LutColorSpace::AdobeRgb,
                    _ => LutColorSpace::Srgb,
                };
                if let Some(parent) = p.parent() {
                    if !parent.as_os_str().is_empty() {
                        std::fs::create_dir_all(parent)?;
                    }
                }
                engine.bake_lumix_lut(&composed, store, space, 33, p)?;
            }
            let render_summary = if let (Some(ref inp), Some(ref outp)) = (input, render_out) {
                let mut render_rec = composed.clone();
                render_rec.export.format =
                    spektrafilm_studio::engine::infer_export_format(outp, render_rec.export.format);
                Some(engine.render_file_to_file(
                    inp,
                    outp,
                    &render_rec,
                    store,
                    None,
                    None,
                    overwrite,
                )?)
            } else {
                None
            };

            let cands: Vec<Value> = report
                .candidates
                .iter()
                .map(|c| {
                    json!({
                        "rank": c.rank,
                        "film_id": c.film_id,
                        "film_name": c.film_name,
                        "print_profile": c.print_profile,
                        "print_name": c.print_name,
                        "scan_film": c.scan_film,
                        "score_pct": c.score_pct,
                        "is_bw": c.is_bw,
                        "is_positive": c.is_positive,
                    })
                })
                .collect();
            Ok(json!({
                "selected_rank": chosen.rank,
                "selected_film_id": chosen.film_id,
                "elapsed_ms": report.elapsed_ms,
                "signature": report.signature,
                "target_sharpness_score": report.target_sharpness_score,
                "candidates": cands,
                "recipe": composed,
                "out_recipe": out_recipe.map(|p| p.display().to_string()),
                "out_lut": out_lut.map(|p| p.display().to_string()),
                "render": render_summary,
            }))
        }
        other => bail!("unknown MCP tool '{other}'"),
    }
}

pub fn run_batch_dir(
    engine: &StudioEngine,
    store: &UserStore,
    input_dir: &Path,
    output_dir: &Path,
    recipe: &StudioRecipe,
    overwrite: bool,
) -> Result<Vec<spektrafilm_studio::RenderSummary>> {
    if !input_dir.is_dir() {
        bail!("input_dir '{}' is not a directory", input_dir.display());
    }
    std::fs::create_dir_all(output_dir)?;
    let mut files: Vec<PathBuf> = std::fs::read_dir(input_dir)?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| p.is_file() && is_supported_image(p))
        .collect();
    files.sort();

    let ext = recipe.export.format.extension();
    let mut results = Vec::with_capacity(files.len());
    for file in files {
        let stem = file
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("image");
        let file_name = file
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(stem);
        let file_recipe = recipe.with_batch_file_seed(file_name);
        let out_path = output_dir.join(format!("{stem}_analog.{ext}"));
        let summary = engine.render_file_to_file(
            &file,
            &out_path,
            &file_recipe,
            store,
            None,
            None,
            overwrite,
        )?;
        results.push(summary);
    }
    Ok(results)
}

fn is_supported_image(path: &Path) -> bool {
    if is_raw_extension(path) {
        return true;
    }
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("jpg" | "jpeg" | "png" | "tif" | "tiff")
    )
}

fn req_path(args: &Value, key: &str) -> Result<PathBuf> {
    let s = args
        .get(key)
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow::anyhow!("missing required string argument '{key}'"))?;
    Ok(PathBuf::from(s))
}

fn resolve_recipe_arg(args: &Value, store: &UserStore) -> Result<StudioRecipe> {
    if let Some(val) = args.get("recipe") {
        return StudioRecipe::from_json_str(&val.to_string());
    }
    if let Some(preset_id) = args.get("preset").and_then(|v| v.as_str()) {
        return store.load_preset(preset_id);
    }
    Ok(StudioRecipe::default())
}

fn parse_color_space_opt(val: Option<&Value>) -> Option<WorkingColorSpace> {
    match val.and_then(|v| v.as_str()) {
        Some("srgb") => Some(WorkingColorSpace::Srgb),
        Some("adobe_rgb") | Some("adobe-rgb") => Some(WorkingColorSpace::AdobeRgb),
        Some("display_p3") | Some("display-p3") | Some("p3") => Some(WorkingColorSpace::DisplayP3),
        _ => None,
    }
}

fn enforce_allowed_existing(path: &Path, allowed_dirs: &[PathBuf]) -> Result<()> {
    if allowed_dirs.is_empty() {
        return Ok(());
    }
    let canon = path
        .canonicalize()
        .with_context(|| format!("path '{}' does not exist", path.display()))?;
    if allowed_dirs.iter().any(|dir| canon.starts_with(dir)) {
        Ok(())
    } else {
        bail!(
            "access denied: '{}' is outside allowed directories",
            path.display()
        )
    }
}

fn validate_recipe_lut_access(recipe: &StudioRecipe, allowed_dirs: &[PathBuf]) -> Result<()> {
    if allowed_dirs.is_empty() {
        return Ok(());
    }
    if let Some(lut_id) = &recipe.lut.lut_id {
        if !UserStore::is_plain_id(lut_id) {
            enforce_allowed_existing(Path::new(lut_id), allowed_dirs)?;
        }
    }
    Ok(())
}

fn enforce_allowed_output(path: &Path, allowed_dirs: &[PathBuf]) -> Result<()> {
    if allowed_dirs.is_empty() {
        return Ok(());
    }
    // Reject lexical `..` segments in output path
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        bail!(
            "access denied: path traversal '..' not allowed in '{}'",
            path.display()
        );
    }
    if path.exists() {
        return enforce_allowed_existing(path, allowed_dirs);
    }
    // Walk up to nearest existing ancestor directory and verify it is inside allowed_dirs
    let mut cur = path.parent();
    while let Some(p) = cur {
        if p.as_os_str().is_empty() {
            break;
        }
        if p.exists() {
            let canon = p.canonicalize().with_context(|| {
                format!("cannot resolve output ancestor '{}'", p.display())
            })?;
            if allowed_dirs.iter().any(|dir| canon.starts_with(dir)) {
                return Ok(());
            } else {
                bail!(
                    "access denied: '{}' is outside allowed directories",
                    path.display()
                );
            }
        }
        cur = p.parent();
    }
    let cwd = std::env::current_dir()?.canonicalize()?;
    if allowed_dirs.iter().any(|dir| cwd.starts_with(dir)) {
        Ok(())
    } else {
        bail!(
            "access denied: '{}' is outside allowed directories",
            path.display()
        )
    }
}

#[cfg(test)]
mod mcp_match_tests {
    use super::*;

    #[test]
    fn test_mcp_lists_and_dispatches_match_analog_reference() {
        let defs = tool_definitions();
        let names: Vec<&str> = defs
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t.get("name").and_then(|v| v.as_str()))
            .collect();
        assert!(
            names.contains(&"match_analog_reference"),
            "MCP tool_definitions missing match_analog_reference: {names:?}"
        );

        let tmp = std::env::temp_dir().join(format!("lm_mcp_match_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let ref_png = tmp.join("ref.png");
        let mut img = image::RgbImage::new(48, 48);
        for y in 0..48 {
            for x in 0..48 {
                img.put_pixel(x, y, image::Rgb([(x * 4) as u8, (y * 4) as u8, 90]));
            }
        }
        img.save(&ref_png).unwrap();

        let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("data");
        let engine = StudioEngine::new_cpu_only(&data_dir).unwrap();
        let store = UserStore::new(tmp.join("user"));
        let allowed = vec![tmp.canonicalize().unwrap()];

        // Reject outside allowed_dirs
        let bad = dispatch_tool(
            "match_analog_reference",
            &json!({ "reference": data_dir.join("..").join("README.md").to_string_lossy() }),
            &engine,
            &store,
            &allowed,
        );
        assert!(bad.is_err(), "MCP must enforce allowed_dirs on reference path");

        // Succeed inside allowed_dirs
        let ok = dispatch_tool(
            "match_analog_reference",
            &json!({ "reference": ref_png.to_string_lossy() }),
            &engine,
            &store,
            &allowed,
        )
        .expect("MCP match_analog_reference should succeed");
        assert_eq!(ok["candidates"].as_array().map(|a| a.len()), Some(3));
        assert!(ok.get("signature").is_some());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
