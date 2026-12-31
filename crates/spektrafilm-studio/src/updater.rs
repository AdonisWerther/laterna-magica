use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use spektrafilm_core::profile;

use crate::catalog::ProfileSummary;

/// Metadata about installed Spektrafilm overlay data (profiles, filters, spectral LUTs).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OverlayManifest {
    pub source_label: String,
    pub updated_at_unix: u64,
    pub imported_profiles: Vec<String>,
    pub imported_assets: Vec<String>,
}

/// Summary returned after an update/import operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateReport {
    pub source_label: String,
    pub profiles_imported: usize,
    pub assets_imported: usize,
    pub skipped_invalid: usize,
    pub profile_ids: Vec<String>,
}

/// Information about a GitHub release of upstream `spektrafilm` or `darktable-spektrafilm`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteReleaseInfo {
    pub repo: String,
    pub tag_name: String,
    pub name: String,
    pub published_at: String,
    pub html_url: String,
    pub zipball_url: String,
}

pub const DEFAULT_UPSTREAM_REPOS: &[(&str, &str)] = &[
    ("andreavolpato/spektrafilm", "Upstream Spektrafilm (Python / Profile)"),
    ("darktable-org/darktable-spektrafilm", "Darktable Spektrafilm Datenpaket"),
    ("turbasvin/spektrafilm-rs", "Spektrafilm-RS (Rust Datenpaket)"),
];

/// Read the active overlay manifest if present.
pub fn read_overlay_manifest(overlay_dir: &Path) -> Option<OverlayManifest> {
    let raw = fs::read_to_string(overlay_dir.join("manifest.json")).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Import a single `.json` film or paper profile into `overlay_dir/profiles/` after full schema validation.
pub fn import_profile_json(json_path: &Path, overlay_dir: &Path) -> Result<ProfileSummary> {
    let prof = profile::load_profile(json_path)
        .map_err(|e| anyhow::anyhow!("Ungültiges Spektrafilm-Profil '{}': {e}", json_path.display()))?;
    let stem = json_path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(sanitize_stem)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("Ungültiger Dateiname für Profil"))?;

    let profiles_dir = overlay_dir.join("profiles");
    fs::create_dir_all(&profiles_dir)?;
    let dest = profiles_dir.join(format!("{stem}.json"));
    fs::copy(json_path, &dest)
        .with_context(|| format!("failed to copy profile to {}", dest.display()))?;

    let mut manifest = read_overlay_manifest(overlay_dir).unwrap_or_default();
    manifest.source_label = format!("Einzelimport: {stem}.json");
    manifest.updated_at_unix = unix_now();
    if !manifest.imported_profiles.contains(&stem) {
        manifest.imported_profiles.push(stem.clone());
        manifest.imported_profiles.sort();
    }
    write_overlay_manifest(overlay_dir, &manifest)?;

    Ok(ProfileSummary::from_profile(stem, &prof, true))
}

/// Import a newer Spektrafilm `.zip` archive (e.g. GitHub release zipball or data pack) into `overlay_dir`.
/// Automatically backs up existing overlay data first so rollback is always possible.
pub fn import_spektrafilm_archive(
    zip_path: &Path,
    overlay_dir: &Path,
    source_label: Option<&str>,
) -> Result<UpdateReport> {
    let file = File::open(zip_path)
        .with_context(|| format!("failed to open archive {}", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(file).context("invalid ZIP archive")?;

    let staging = overlay_dir.join(".staging_import");
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(staging.join("profiles"))?;

    let mut imported_profiles = Vec::new();
    let mut imported_assets = Vec::new();
    let mut skipped_invalid = 0usize;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let raw_name = entry.name().replace('\\', "/");
        if raw_name.contains("..") {
            continue;
        }
        let lower = raw_name.to_ascii_lowercase();
        let file_name = match raw_name.rsplit('/').next() {
            Some(f) if !f.is_empty() => f.to_string(),
            _ => continue,
        };

        // 1. Film / paper JSON profiles (either under .../profiles/*.json or top-level valid profile json)
        if lower.ends_with(".json") && (lower.contains("/profiles/") || lower.starts_with("profiles/")) {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            let tmp_path = staging.join("profiles").join(&file_name);
            fs::write(&tmp_path, &bytes)?;
            match profile::load_profile(&tmp_path) {
                Ok(_) => {
                    let stem = Path::new(&file_name)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .map(sanitize_stem)
                        .unwrap_or_default();
                    if !stem.is_empty() {
                        let final_staged = staging.join("profiles").join(format!("{stem}.json"));
                        if final_staged != tmp_path {
                            let _ = fs::rename(&tmp_path, &final_staged);
                        }
                        if !imported_profiles.contains(&stem) {
                            imported_profiles.push(stem);
                        }
                    } else {
                        let _ = fs::remove_file(&tmp_path);
                        skipped_invalid += 1;
                    }
                }
                Err(_) => {
                    let _ = fs::remove_file(&tmp_path);
                    skipped_invalid += 1;
                }
            }
            continue;
        }

        // 2. Neutral filters / spectral LUTs / license
        if lower.ends_with("neutral_filters.json")
            || lower.contains("/filters/")
            || lower.contains("/luts/")
            || lower.ends_with(".npy")
        {
            let rel_subdir = if lower.contains("/filters/") || lower.ends_with("neutral_filters.json") {
                "filters"
            } else {
                "luts"
            };
            let dir = staging.join(rel_subdir);
            fs::create_dir_all(&dir)?;
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            fs::write(dir.join(&file_name), &bytes)?;
            imported_assets.push(format!("{rel_subdir}/{file_name}"));
        }
    }

    if imported_profiles.is_empty() && imported_assets.is_empty() {
        let _ = fs::remove_dir_all(&staging);
        bail!(
            "Keine gültigen Spektrafilm-Profile oder Daten in '{}' gefunden",
            zip_path.display()
        );
    }

    imported_profiles.sort();
    imported_assets.sort();

    commit_staged_overlay(
        &staging,
        overlay_dir,
        source_label
            .map(String::from)
            .unwrap_or_else(|| {
                zip_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("ZIP-Import")
                    .to_string()
            }),
        &imported_profiles,
        &imported_assets,
        skipped_invalid,
    )
}

/// Import profiles & assets from an unpacked local Spektrafilm directory.
pub fn import_spektrafilm_directory(dir_path: &Path, overlay_dir: &Path) -> Result<UpdateReport> {
    if !dir_path.is_dir() {
        bail!("Ordner existiert nicht: {}", dir_path.display());
    }
    let staging = overlay_dir.join(".staging_import");
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(staging.join("profiles"))?;

    let mut imported_profiles = Vec::new();
    let mut imported_assets = Vec::new();
    let mut skipped_invalid = 0usize;

    collect_dir_recursive(
        dir_path,
        &staging,
        &mut imported_profiles,
        &mut imported_assets,
        &mut skipped_invalid,
    )?;

    if imported_profiles.is_empty() && imported_assets.is_empty() {
        let _ = fs::remove_dir_all(&staging);
        bail!(
            "Keine gültigen Spektrafilm-Profile (.json) in '{}' gefunden",
            dir_path.display()
        );
    }

    imported_profiles.sort();
    imported_assets.sort();

    commit_staged_overlay(
        &staging,
        overlay_dir,
        format!(
            "Ordner: {}",
            dir_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("lokal")
        ),
        &imported_profiles,
        &imported_assets,
        skipped_invalid,
    )
}

fn collect_dir_recursive(
    dir: &Path,
    staging: &Path,
    imported_profiles: &mut Vec<String>,
    imported_assets: &mut Vec<String>,
    skipped_invalid: &mut usize,
) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.starts_with('.') || name == "target" || name == "node_modules" {
                continue;
            }
            collect_dir_recursive(&path, staging, imported_profiles, imported_assets, skipped_invalid)?;
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();

        if ext == "json" {
            if file_name.eq_ignore_ascii_case("neutral_filters.json") {
                let d = staging.join("filters");
                fs::create_dir_all(&d)?;
                fs::copy(&path, d.join(&file_name))?;
                imported_assets.push(format!("filters/{file_name}"));
            } else if profile::load_profile(&path).is_ok() {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()).map(sanitize_stem) {
                    if !stem.is_empty() {
                        fs::copy(&path, staging.join("profiles").join(format!("{stem}.json")))?;
                        if !imported_profiles.contains(&stem) {
                            imported_profiles.push(stem);
                        }
                    }
                }
            } else {
                *skipped_invalid += 1;
            }
        } else if ext == "npy" {
            let d = staging.join("luts");
            fs::create_dir_all(&d)?;
            fs::copy(&path, d.join(&file_name))?;
            imported_assets.push(format!("luts/{file_name}"));
        }
    }
    Ok(())
}

fn commit_staged_overlay(
    staging: &Path,
    overlay_dir: &Path,
    source_label: String,
    imported_profiles: &[String],
    imported_assets: &[String],
    skipped_invalid: usize,
) -> Result<UpdateReport> {
    fs::create_dir_all(overlay_dir)?;

    // Backup previous overlay state (profiles/filters/luts/manifest.json) for 1-click rollback
    let backup = overlay_dir.join(".backup");
    let _ = fs::remove_dir_all(&backup);
    if overlay_dir.join("profiles").exists() || overlay_dir.join("manifest.json").exists() {
        fs::create_dir_all(&backup)?;
        for sub in ["profiles", "filters", "luts"] {
            let src = overlay_dir.join(sub);
            if src.is_dir() {
                copy_dir_all(&src, &backup.join(sub))?;
            }
        }
        if overlay_dir.join("manifest.json").exists() {
            let _ = fs::copy(overlay_dir.join("manifest.json"), backup.join("manifest.json"));
        }
    }

    // Merge staged files into overlay_dir (preserving previously imported user profiles not overwritten)
    for sub in ["profiles", "filters", "luts"] {
        let src = staging.join(sub);
        if src.is_dir() {
            copy_dir_all(&src, &overlay_dir.join(sub))?;
        }
    }
    let _ = fs::remove_dir_all(staging);

    let mut all_profiles = Vec::new();
    if let Ok(rd) = fs::read_dir(overlay_dir.join("profiles")) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) == Some("json") {
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    all_profiles.push(stem.to_string());
                }
            }
        }
    }
    all_profiles.sort();

    let manifest = OverlayManifest {
        source_label: source_label.clone(),
        updated_at_unix: unix_now(),
        imported_profiles: all_profiles,
        imported_assets: imported_assets.to_vec(),
    };
    write_overlay_manifest(overlay_dir, &manifest)?;

    Ok(UpdateReport {
        source_label,
        profiles_imported: imported_profiles.len(),
        assets_imported: imported_assets.len(),
        skipped_invalid,
        profile_ids: imported_profiles.to_vec(),
    })
}

/// Restore previous overlay snapshot created before the last import.
pub fn rollback_overlay(overlay_dir: &Path) -> Result<()> {
    let backup = overlay_dir.join(".backup");
    if !backup.is_dir() {
        bail!("Kein Backup für Rollback vorhanden");
    }
    for sub in ["profiles", "filters", "luts"] {
        let dst = overlay_dir.join(sub);
        let _ = fs::remove_dir_all(&dst);
        let src = backup.join(sub);
        if src.is_dir() {
            copy_dir_all(&src, &dst)?;
        }
    }
    let _ = fs::remove_file(overlay_dir.join("manifest.json"));
    if backup.join("manifest.json").exists() {
        let _ = fs::copy(backup.join("manifest.json"), overlay_dir.join("manifest.json"));
    }
    Ok(())
}

/// Remove all user overlay data and revert cleanly to the bundled Spektrafilm profiles.
pub fn reset_overlay(overlay_dir: &Path) -> Result<()> {
    for sub in ["profiles", "filters", "luts", ".staging_import"] {
        let p = overlay_dir.join(sub);
        if p.exists() {
            let _ = fs::remove_dir_all(&p);
        }
    }
    let m = overlay_dir.join("manifest.json");
    if m.exists() {
        let _ = fs::remove_file(&m);
    }
    Ok(())
}

/// Check the latest GitHub release (or default branch archive fallback) for an upstream Spektrafilm repo.
/// Uses the OS `curl` binary (built-in on Windows 10/11, Linux, macOS) so no native OpenSSL/TLS cross-compile is required.
pub fn check_github_latest_release(repo: &str) -> Result<RemoteReleaseInfo> {
    if !is_safe_github_repo(repo) {
        bail!("Ungültiger GitHub-Repo-Name: '{repo}'");
    }
    let api_url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let body = http_get_text(&api_url);
    if let Ok(json_str) = body {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&json_str) {
            if let Some(tag) = val.get("tag_name").and_then(|v| v.as_str()) {
                return Ok(RemoteReleaseInfo {
                    repo: repo.to_string(),
                    tag_name: tag.to_string(),
                    name: val
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or(tag)
                        .to_string(),
                    published_at: val
                        .get("published_at")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    html_url: val
                        .get("html_url")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    zipball_url: val
                        .get("zipball_url")
                        .and_then(|v| v.as_str())
                        .map(String::from)
                        .unwrap_or_else(|| {
                            format!("https://github.com/{repo}/archive/refs/tags/{tag}.zip")
                        }),
                });
            }
        }
    }

    // Fallback: latest main branch archive (e.g. for repos without tagged releases)
    let repo_api = format!("https://api.github.com/repos/{repo}");
    let repo_json = http_get_text(&repo_api)?;
    let val: serde_json::Value =
        serde_json::from_str(&repo_json).context("invalid GitHub repo JSON")?;
    let default_branch = val
        .get("default_branch")
        .and_then(|v| v.as_str())
        .unwrap_or("main");
    Ok(RemoteReleaseInfo {
        repo: repo.to_string(),
        tag_name: default_branch.to_string(),
        name: format!("{repo} ({default_branch})"),
        published_at: val
            .get("pushed_at")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        html_url: format!("https://github.com/{repo}"),
        zipball_url: format!("https://github.com/{repo}/archive/refs/heads/{default_branch}.zip"),
    })
}

/// Download a GitHub release/branch zipball and import all validated Spektrafilm profiles into `overlay_dir`.
pub fn download_and_install_release(
    release: &RemoteReleaseInfo,
    overlay_dir: &Path,
) -> Result<UpdateReport> {
    if !release.zipball_url.starts_with("https://") {
        bail!("Nur HTTPS-Downloads sind zulässig");
    }
    fs::create_dir_all(overlay_dir)?;
    let tmp_zip = overlay_dir.join(".download_release.zip");
    http_download_file(&release.zipball_url, &tmp_zip)?;
    let label = format!("{} @ {}", release.repo, release.tag_name);
    let report = import_spektrafilm_archive(&tmp_zip, overlay_dir, Some(&label));
    let _ = fs::remove_file(&tmp_zip);
    report
}

fn is_safe_github_repo(repo: &str) -> bool {
    let parts: Vec<&str> = repo.split('/').collect();
    parts.len() == 2
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        })
}

fn hidden_curl_command() -> std::process::Command {
    let mut cmd = std::process::Command::new(curl_bin());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn http_get_text(url: &str) -> Result<String> {
    let out = hidden_curl_command()
        .args([
            "-fsSL",
            "--max-time",
            "20",
            "-H",
            "User-Agent: SpektrafilmStudio/0.2",
            "-H",
            "Accept: application/vnd.github+json",
            url,
        ])
        .output()
        .context("curl konnte nicht gestartet werden")?;
    if !out.status.success() {
        bail!(
            "HTTP-Abruf fehlgeschlagen ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

fn http_download_file(url: &str, dest: &Path) -> Result<()> {
    let status = hidden_curl_command()
        .args([
            "-fsSL",
            "--max-time",
            "90",
            "-H",
            "User-Agent: SpektrafilmStudio/0.2",
            "-o",
            &dest.to_string_lossy(),
            url,
        ])
        .status()
        .context("curl-Download konnte nicht gestartet werden")?;
    if !status.success() {
        bail!("Download fehlgeschlagen ({status})");
    }
    Ok(())
}

fn curl_bin() -> &'static str {
    if cfg!(windows) { "curl.exe" } else { "curl" }
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let dst_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &dst_path)?;
        } else {
            fs::copy(entry.path(), dst_path)?;
        }
    }
    Ok(())
}

fn write_overlay_manifest(overlay_dir: &Path, manifest: &OverlayManifest) -> Result<()> {
    fs::create_dir_all(overlay_dir)?;
    let mut f = File::create(overlay_dir.join("manifest.json"))?;
    let json = serde_json::to_string_pretty(manifest)?;
    f.write_all(json.as_bytes())?;
    Ok(())
}

fn sanitize_stem(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .collect()
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
