use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use spektrafilm_lut::{Lut3D, LutColorSpace};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::recipe::StudioRecipe;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LutEntry {
    pub id: String,
    pub display_name: String,
    pub filename: String,
    pub path: PathBuf,
    pub size: usize,
    pub detected_space: LutColorSpace,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresetSummary {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
}

/// Portable user library (`./user/presets/` and `./user/luts/`) shared by GUI, CLI, and MCP.
#[derive(Debug, Clone)]
pub struct UserStore {
    root: PathBuf,
}

impl UserStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Resolve `./user` next to the running executable (or `./user` in current working dir).
    pub fn default_portable_near_exe() -> Self {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                #[cfg(target_os = "macos")]
                if dir.join("..").join("Resources").join("data").is_dir() {
                    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
                        return Self::new(
                            PathBuf::from(home)
                                .join("Library")
                                .join("Application Support")
                                .join("Laterna Magica"),
                        );
                    }
                }
                let candidate = dir.join("user");
                if candidate.exists() || dir.join("data").exists() {
                    return Self::new(candidate);
                }
            }
        }
        Self::new(PathBuf::from("user"))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn luts_dir(&self) -> PathBuf {
        self.root.join("luts")
    }

    pub fn presets_dir(&self) -> PathBuf {
        self.root.join("presets")
    }

    pub fn spektrafilm_overlay_dir(&self) -> PathBuf {
        self.root.join("spektrafilm_data")
    }

    pub fn ui_theme_path(&self) -> PathBuf {
        self.root.join("ui_theme.json")
    }

    fn ensure_dirs(&self) -> Result<()> {
        std::fs::create_dir_all(self.luts_dir())?;
        std::fs::create_dir_all(self.presets_dir())?;
        Ok(())
    }

    /// Validate and copy an external `.cube` or `.vlt` file into the managed LUT library.
    pub fn import_lut(&self, src_path: &Path) -> Result<LutEntry> {
        self.ensure_dirs()?;
        let parsed = Lut3D::from_file(src_path)?;
        let ext = src_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_else(|| "cube".to_string());
        if spektrafilm_lut::LutFileFormat::from_extension(&ext).is_none() {
            bail!("unsupported LUT extension .{ext} (expected .cube, .vlt, .3dl, .csp, .look, or .clf)");
        }
        let stem = src_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("lumix_lut");
        let id = slugify(stem);
        let filename = format!("{id}.{ext}");
        let dst = self.luts_dir().join(&filename);
        std::fs::copy(src_path, &dst)
            .with_context(|| format!("failed to copy LUT to {}", dst.display()))?;

        let display_name = parsed
            .title
            .clone()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| stem.to_string());

        Ok(LutEntry {
            id,
            display_name,
            filename,
            path: dst,
            size: parsed.size,
            detected_space: parsed.detected_color_space(),
        })
    }

    /// List all valid `.cube` and `.vlt` LUTs in the managed library.
    pub fn list_luts(&self) -> Result<Vec<LutEntry>> {
        let dir = self.luts_dir();
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut entries = Vec::new();
        for item in std::fs::read_dir(&dir)? {
            let item = item?;
            let path = item.path();
            if !path.is_file() {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase());
            if ext
                .as_deref()
                .and_then(spektrafilm_lut::LutFileFormat::from_extension)
                .is_none()
            {
                continue;
            }
            let Ok(parsed) = Lut3D::from_file(&path) else {
                continue;
            };
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("lut")
                .to_string();
            let filename = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&stem)
                .to_string();
            let display_name = parsed
                .title
                .clone()
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| stem.clone());
            entries.push(LutEntry {
                id: stem,
                display_name,
                filename,
                path,
                size: parsed.size,
                detected_space: parsed.detected_color_space(),
            });
        }
        entries.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(entries)
    }

    /// Returns true if `id` is a safe single-segment identifier without path separators or `..`.
    pub fn is_plain_id(id: &str) -> bool {
        let trimmed = id.trim();
        !trimmed.is_empty()
            && !trimmed.contains('/')
            && !trimmed.contains('\\')
            && !trimmed.contains("..")
            && !trimmed.contains(':')
    }

    /// Resolve a `lut_id` (logical ID, filename, or direct file path) to an existing LUT file path.
    pub fn resolve_lut(&self, lut_id: &str) -> Result<PathBuf> {
        let trimmed = lut_id.trim();
        if trimmed.is_empty() {
            bail!("empty lut_id");
        }
        if Self::is_plain_id(trimmed) {
            let dir = self.luts_dir();
            for candidate in [
                dir.join(trimmed),
                dir.join(format!("{trimmed}.cube")),
                dir.join(format!("{trimmed}.vlt")),
                dir.join(format!("{trimmed}.3dl")),
                dir.join(format!("{trimmed}.csp")),
                dir.join(format!("{trimmed}.look")),
                dir.join(format!("{trimmed}.clf")),
            ] {
                if candidate.is_file() {
                    return Ok(candidate);
                }
            }
        } else {
            let direct = PathBuf::from(trimmed);
            if direct.is_file() {
                return Ok(direct);
            }
        }
        bail!(
            "LUT '{lut_id}' not found in user library ({})",
            self.luts_dir().display()
        )
    }

    /// Save a `StudioRecipe` as `<root>/presets/<slug>.sfrecipe.json`.
    pub fn save_preset(&self, recipe: &StudioRecipe) -> Result<PathBuf> {
        recipe.validate()?;
        self.ensure_dirs()?;
        let id = slugify(&recipe.name);
        let path = self.presets_dir().join(format!("{id}.sfrecipe.json"));
        let json = recipe.to_json_pretty()?;
        std::fs::write(&path, json)
            .with_context(|| format!("failed to write preset {}", path.display()))?;
        Ok(path)
    }

    pub fn load_preset(&self, id: &str) -> Result<StudioRecipe> {
        let clean = id.trim().trim_end_matches(".sfrecipe.json");
        if !Self::is_plain_id(clean) {
            bail!("invalid preset id '{id}': path separators and '..' are not allowed");
        }
        let path = self.presets_dir().join(format!("{clean}.sfrecipe.json"));
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("preset '{id}' not found at {}", path.display()))?;
        StudioRecipe::from_json_str(&text)
    }

    pub fn delete_preset(&self, id: &str) -> Result<()> {
        let clean = id.trim().trim_end_matches(".sfrecipe.json");
        if !Self::is_plain_id(clean) {
            bail!("invalid preset id '{id}': path separators and '..' are not allowed");
        }
        let path = self.presets_dir().join(format!("{clean}.sfrecipe.json"));
        if path.is_file() {
            std::fs::remove_file(&path)?;
        }
        Ok(())
    }

    pub fn list_presets(&self) -> Result<Vec<PresetSummary>> {
        let dir = self.presets_dir();
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for item in std::fs::read_dir(&dir)? {
            let item = item?;
            let path = item.path();
            let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if !fname.ends_with(".sfrecipe.json") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(recipe) = StudioRecipe::from_json_str(&text) else {
                continue;
            };
            let id = fname.trim_end_matches(".sfrecipe.json").to_string();
            out.push(PresetSummary {
                id,
                name: recipe.name,
                path,
            });
        }
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        Ok(out)
    }

    /// Export a recipe plus its referenced LUT (if any) into a portable `.sfpreset.zip` bundle.
    pub fn export_preset_bundle(&self, recipe: &StudioRecipe, out_zip: &Path) -> Result<()> {
        recipe.validate()?;
        if let Some(parent) = out_zip.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let file = File::create(out_zip)
            .with_context(|| format!("failed to create bundle {}", out_zip.display()))?;
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        zip.start_file("recipe.sfrecipe.json", opts)?;
        zip.write_all(recipe.to_json_pretty()?.as_bytes())?;

        if let Some(lut_id) = &recipe.lut.lut_id {
            let lut_path = self.resolve_lut(lut_id)?;
            let fname = lut_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("look.cube");
            let bytes = std::fs::read(&lut_path)?;
            zip.start_file(format!("lut/{fname}"), opts)?;
            zip.write_all(&bytes)?;
        }

        zip.finish()?;
        Ok(())
    }

    /// Import a `.sfpreset.zip` bundle into this store (installing both LUT and preset).
    pub fn import_preset_bundle(&self, zip_path: &Path) -> Result<StudioRecipe> {
        self.ensure_dirs()?;
        let file = File::open(zip_path)
            .with_context(|| format!("failed to open bundle {}", zip_path.display()))?;
        let mut archive = ZipArchive::new(file)?;

        let mut recipe_json = String::new();
        {
            let mut rf = archive
                .by_name("recipe.sfrecipe.json")
                .context("bundle missing recipe.sfrecipe.json")?;
            rf.read_to_string(&mut recipe_json)?;
        }
        let mut recipe = StudioRecipe::from_json_str(&recipe_json)?;

        // Extract any bundled LUT under `lut/`
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            let name = entry.name().to_string();
            if let Some(rel) = name.strip_prefix("lut/") {
                if rel.is_empty() || rel.contains('/') || rel.contains('\\') || rel.contains("..") {
                    continue;
                }
                let mut bytes = Vec::new();
                entry.read_to_end(&mut bytes)?;
                let tmp = self.luts_dir().join(format!(".tmp_{rel}"));
                std::fs::write(&tmp, &bytes)?;
                let res = self.import_lut(&tmp);
                let _ = std::fs::remove_file(&tmp);
                let imported_lut = res?;
                recipe.lut.lut_id = Some(imported_lut.id);
                recipe.lut.lut_name = Some(imported_lut.display_name);
                break;
            }
        }

        self.save_preset(&recipe)?;
        Ok(recipe)
    }
}

pub fn slugify(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_sep = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep && !out.is_empty() {
            out.push('_');
            prev_sep = true;
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "untitled".to_string()
    } else {
        trimmed.to_string()
    }
}
