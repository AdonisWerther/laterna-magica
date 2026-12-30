//! Portable runtime bootstrap for Video Magica.
//!
//! Release builds embed a compressed payload archive containing the bundled
//! `ffmpeg/` folder (FFmpeg + FFprobe shared build with its DLLs and license)
//! and the Laterna Magica `data/` tree (film/print profiles, i18n catalogs,
//! ICC data, LUTs and license texts). On first launch the archive is extracted
//! into a per-payload cache directory; later launches reuse the extracted
//! files directly.
//!
//! Development builds without `VIDEO_MAGICA_PAYLOAD_ZIP` fall back to the
//! repository's `data/` folder and a locally discovered FFmpeg installation.

use std::fs::{self, File};
use std::io::{self, Cursor};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};
use zip::ZipArchive;

/// Compressed runtime payload embedded into `VideoMagica.exe`.
/// Empty when built without `VIDEO_MAGICA_PAYLOAD_ZIP` (development mode).
pub const EMBEDDED_PAYLOAD: &[u8] = include_bytes!(env!("VIDEO_MAGICA_PAYLOAD_PATH"));
/// Content-derived identifier of the embedded payload (`dev` when empty).
pub const PAYLOAD_ID: &str = env!("VIDEO_MAGICA_PAYLOAD_ID");
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

pub const CACHE_DIR_ENV: &str = "VIDEO_MAGICA_CACHE_DIR";
pub const USER_DIR_ENV: &str = "VIDEO_MAGICA_USER_DIR";
pub const DATA_DIR_ENV: &str = "VIDEO_MAGICA_DATA_DIR";
pub const FFMPEG_DIR_ENV: &str = "SPEKTRAFILM_FFMPEG_DIR";

fn ffmpeg_names() -> (&'static str, &'static str) {
    if cfg!(windows) {
        ("ffmpeg.exe", "ffprobe.exe")
    } else {
        ("ffmpeg", "ffprobe")
    }
}

/// Resolved locations of the runtime assets used by the app.
#[derive(Debug, Clone)]
pub struct Runtime {
    /// True when the assets came from the embedded payload archive.
    pub bundled: bool,
    pub payload_id: String,
    /// Extraction directory of the embedded payload (`None` in dev mode).
    pub runtime_dir: Option<PathBuf>,
    pub cache_root: PathBuf,
    pub data_dir: PathBuf,
    pub ffmpeg_dir: Option<PathBuf>,
    pub user_dir: PathBuf,
}

impl Runtime {
    /// Resolve (and extract, if necessary) the runtime for this executable.
    pub fn prepare() -> Result<Self> {
        let bundled = !EMBEDDED_PAYLOAD.is_empty();
        let (runtime_dir, cache_root, data_dir, ffmpeg_dir) = if bundled {
            // Pick the first writable runtime location. The executable folder
            // comes first so a portable copy keeps its extracted runtime next
            // to itself; local app data and temp are fallbacks for read-only
            // or policy-restricted install folders.
            let (runtime_parent, cache_root) = choose_runtime_parent()?;
            let dir = runtime_parent.join(PAYLOAD_ID);
            ensure_extracted(&dir, EMBEDDED_PAYLOAD, PAYLOAD_ID)?;
            let ffmpeg_dir = dir.join("ffmpeg");
            if !has_ffmpeg_tools(&ffmpeg_dir) {
                bail!(
                    "embedded runtime payload is missing ffmpeg.exe/ffprobe.exe under {}",
                    ffmpeg_dir.display()
                );
            }
            (
                Some(dir.clone()),
                cache_root,
                dir.join("data"),
                Some(ffmpeg_dir),
            )
        } else {
            let data_dir = dev_data_dir()?;
            let ffmpeg_dir = dev_ffmpeg_dir();
            (None, preferred_cache_root(), data_dir, ffmpeg_dir)
        };

        if !data_dir.join("profiles").is_dir() {
            bail!(
                "Laterna Magica data directory is missing 'profiles': {}",
                data_dir.display()
            );
        }
        let user_dir = resolve_user_dir(&cache_root);
        Ok(Self {
            bundled,
            payload_id: PAYLOAD_ID.to_string(),
            runtime_dir,
            cache_root,
            data_dir,
            ffmpeg_dir,
            user_dir,
        })
    }

    /// Extracted data directory used by `StudioEngine::new`.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Extracted FFmpeg directory passed to the video pipeline.
    pub fn ffmpeg_dir(&self) -> Option<&Path> {
        self.ffmpeg_dir.as_deref()
    }

    /// User library / settings directory.
    pub fn user_dir(&self) -> &Path {
        &self.user_dir
    }

    /// Human-readable one-line summary for logs and status bars.
    pub fn summary(&self) -> String {
        match (&self.runtime_dir, &self.ffmpeg_dir) {
            (Some(dir), Some(ff)) => format!(
                "bundled runtime {} at {} (FFmpeg: {})",
                self.payload_id,
                dir.display(),
                ff.display()
            ),
            (None, Some(ff)) => format!(
                "development runtime: data {} (FFmpeg: {})",
                self.data_dir.display(),
                ff.display()
            ),
            (None, None) => format!(
                "development runtime: data {} (FFmpeg not found)",
                self.data_dir.display()
            ),
            (Some(dir), None) => format!("bundled runtime at {} (FFmpeg missing)", dir.display()),
        }
    }
}

/// Preferred cache base without probing writability:
/// `VIDEO_MAGICA_CACHE_DIR`, else `%LOCALAPPDATA%\VideoMagica` on Windows,
/// else `~/.local/share/VideoMagica` on Unix-like systems, else a temp folder.
pub fn cache_root_dir() -> PathBuf {
    preferred_cache_root()
}

fn preferred_cache_root() -> PathBuf {
    if let Some(value) = env_nonempty(CACHE_DIR_ENV) {
        return PathBuf::from(value);
    }
    if cfg!(windows) {
        if let Some(local) = env_nonempty("LOCALAPPDATA") {
            return PathBuf::from(local).join("VideoMagica");
        }
        if let Some(appdata) = env_nonempty("APPDATA") {
            return PathBuf::from(appdata).join("VideoMagica");
        }
    } else if let Some(home) = env_nonempty("XDG_DATA_HOME") {
        return PathBuf::from(home).join("VideoMagica");
    } else if let Some(home) = env_nonempty("HOME") {
        return PathBuf::from(home).join(".local/share/VideoMagica");
    }
    std::env::temp_dir().join("VideoMagica")
}

/// Ordered `(runtime_parent, cache_base)` candidates for the bundled runtime.
/// `runtime_parent` directly contains `<payload-id>/`; `cache_base` is where a
/// fallback `user/` folder would live.
fn runtime_parent_candidates() -> Vec<(PathBuf, PathBuf)> {
    let mut candidates: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut push = |runtime_parent: PathBuf, base: PathBuf| {
        if !candidates.iter().any(|(existing, _)| *existing == runtime_parent) {
            candidates.push((runtime_parent, base));
        }
    };

    if let Some(value) = env_nonempty(CACHE_DIR_ENV) {
        let base = PathBuf::from(value);
        push(base.join("runtime"), base);
    }
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        // Portable default: keep the extracted runtime beside the executable
        // (beside the portable `user/` folder).
        push(exe_dir.join("VideoMagica-runtime"), exe_dir);
    }
    let app_base = if cfg!(windows) {
        env_nonempty("LOCALAPPDATA")
            .map(|path| PathBuf::from(path).join("VideoMagica"))
            .or_else(|| {
                env_nonempty("APPDATA").map(|path| PathBuf::from(path).join("VideoMagica"))
            })
    } else if let Some(home) = env_nonempty("XDG_DATA_HOME") {
        Some(PathBuf::from(home).join("VideoMagica"))
    } else {
        env_nonempty("HOME").map(|home| PathBuf::from(home).join(".local/share/VideoMagica"))
    };
    if let Some(base) = app_base {
        push(base.join("runtime"), base);
    }
    let temp_base = std::env::temp_dir().join("VideoMagica");
    push(temp_base.join("runtime"), temp_base);
    candidates
}

fn choose_runtime_parent() -> Result<(PathBuf, PathBuf)> {
    let candidates = runtime_parent_candidates();
    select_writable_runtime_parent(&candidates).map_err(|attempts| {
        anyhow::anyhow!(
            "failed to create runtime cache; no writable location found.\nAttempted:\n{attempts}\nSet VIDEO_MAGICA_CACHE_DIR to a writable folder."
        )
    })
}

fn select_writable_runtime_parent(
    candidates: &[(PathBuf, PathBuf)],
) -> std::result::Result<(PathBuf, PathBuf), String> {
    let mut failures = Vec::new();
    for (runtime_parent, base) in candidates {
        match ensure_writable_dir(runtime_parent) {
            Ok(()) => return Ok((runtime_parent.clone(), base.clone())),
            Err(error) => failures.push(format!("  - {}: {error}", runtime_parent.display())),
        }
    }
    Err(failures.join("\n"))
}

fn ensure_writable_dir(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let probe = dir.join(format!(".vm-write-test-{}", std::process::id()));
    fs::write(&probe, b"ok")?;
    let _ = fs::remove_file(&probe);
    Ok(())
}

fn env_nonempty(key: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(key).filter(|value| !value.is_empty())
}

fn has_ffmpeg_tools(dir: &Path) -> bool {
    let (ffmpeg, ffprobe) = ffmpeg_names();
    dir.join(ffmpeg).is_file() && dir.join(ffprobe).is_file()
}

/// User directory policy: `VIDEO_MAGICA_USER_DIR` override; otherwise a
/// `user/` folder next to the executable (true portable behaviour) when that
/// location is writable; otherwise `<cache_root>/user`.
fn resolve_user_dir(cache_root: &Path) -> PathBuf {
    if let Some(value) = env_nonempty(USER_DIR_ENV) {
        return PathBuf::from(value);
    }
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        let portable = exe_dir.join("user");
        if portable.is_dir() {
            return portable;
        }
        if fs::create_dir_all(&portable).is_ok() {
            let probe = portable.join(".write-probe");
            if fs::write(&probe, b"ok").is_ok() {
                let _ = fs::remove_file(&probe);
                return portable;
            }
            let _ = fs::remove_dir(&portable);
        }
    }
    cache_root.join("user")
}

/// Locate `data/` in development mode: explicit env var, then ancestors of the
/// running executable and working directory (up to eight levels).
fn dev_data_dir() -> Result<PathBuf> {
    if let Some(value) = env_nonempty(DATA_DIR_ENV) {
        let path = PathBuf::from(value);
        if path.join("profiles").is_dir() {
            return Ok(path);
        }
    }
    let starts = [
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf)),
        std::env::current_dir().ok(),
    ];
    for start in starts.into_iter().flatten() {
        let mut dir = start;
        for _ in 0..8 {
            let candidate = dir.join("data");
            if candidate.join("profiles").is_dir() {
                return Ok(candidate);
            }
            if !dir.pop() {
                break;
            }
        }
    }
    bail!(
        "Laterna Magica data directory ('data/profiles') not found; \
         build with VIDEO_MAGICA_PAYLOAD_ZIP set or run from the repository"
    )
}

/// Locate a development FFmpeg installation: env var, executable folder,
/// `ffmpeg/` beside the executable, or the staged packaging folder.
fn dev_ffmpeg_dir() -> Option<PathBuf> {
    if let Some(value) = env_nonempty(FFMPEG_DIR_ENV) {
        let path = PathBuf::from(value);
        if has_ffmpeg_tools(&path) {
            return Some(path);
        }
    }
    let mut dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))?;
    for _ in 0..8 {
        for candidate in [
            dir.clone(),
            dir.join("ffmpeg"),
            dir.join("packaging")
                .join("video-magica")
                .join("ffmpeg"),
        ] {
            if has_ffmpeg_tools(&candidate) {
                return Some(candidate);
            }
        }
        if !dir.pop() {
            break;
        }
    }
    None
}

/// True when `dest` holds a complete extraction of payload `id`.
pub fn is_ready(dest: &Path, id: &str) -> bool {
    let marker = fs::read_to_string(dest.join(".ready")).ok();
    if marker.as_deref() != Some(id) {
        return false;
    }
    if !dest.join("data").join("profiles").is_dir() {
        return false;
    }
    has_ffmpeg_tools(&dest.join("ffmpeg"))
}

/// Extract `payload` into `dest` unless `dest` already contains that payload.
/// Extraction happens in a temporary sibling directory and is renamed into
/// place only after completion, so concurrent launches never observe a
/// partially extracted runtime.
pub fn ensure_extracted(dest: &Path, payload: &[u8], id: &str) -> Result<()> {
    if is_ready(dest, id) {
        return Ok(());
    }
    if payload.is_empty() {
        bail!("no embedded runtime payload (id {id})");
    }
    let parent = dest
        .parent()
        .ok_or_else(|| anyhow::anyhow!("runtime directory has no parent: {}", dest.display()))?;
    fs::create_dir_all(parent)
        .with_context(|| format!("failed to create runtime cache {}", parent.display()))?;
    let name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("runtime");
    let tmp = parent.join(format!(".{name}.tmp-{}", std::process::id()));
    if tmp.exists() {
        let _ = fs::remove_dir_all(&tmp);
    }
    fs::create_dir_all(&tmp).with_context(|| format!("failed to create {}", tmp.display()))?;

    let result = (|| -> Result<()> {
        extract_zip(payload, &tmp)?;
        fs::write(tmp.join(".ready"), id)
            .with_context(|| format!("failed to write runtime marker in {}", tmp.display()))?;
        Ok(())
    })();
    if let Err(err) = result {
        let _ = fs::remove_dir_all(&tmp);
        return Err(err);
    }

    match fs::rename(&tmp, dest) {
        Ok(()) => {}
        Err(rename_err) => {
            if is_ready(dest, id) {
                let _ = fs::remove_dir_all(&tmp);
                return Ok(());
            }
            // A stale/incomplete directory from an older run: replace it once.
            if dest.exists() {
                let _ = fs::remove_dir_all(dest);
            }
            fs::rename(&tmp, dest).with_context(|| {
                format!(
                    "failed to move runtime extraction into place ({} -> {}): {rename_err}",
                    tmp.display(),
                    dest.display()
                )
            })?;
        }
    }
    if !is_ready(dest, id) {
        bail!("runtime extraction incomplete at {}", dest.display());
    }
    Ok(())
}

/// Extract a zip archive into `dest`, rejecting unsafe entry paths.
fn extract_zip(payload: &[u8], dest: &Path) -> Result<usize> {
    let mut archive =
        ZipArchive::new(Cursor::new(payload)).context("embedded runtime archive is corrupt")?;
    let mut files = 0usize;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .with_context(|| format!("failed to read runtime archive entry {index}"))?;
        let Some(relative) = entry.enclosed_name().map(|path| path.to_path_buf()) else {
            bail!("unsafe path in runtime archive: {}", entry.name());
        };
        if relative.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        }) {
            bail!("unsafe path in runtime archive: {}", entry.name());
        }
        let out_path = dest.join(&relative);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)
                .with_context(|| format!("failed to create {}", out_path.display()))?;
            continue;
        }
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
        let mut out = File::create(&out_path)
            .with_context(|| format!("failed to create {}", out_path.display()))?;
        io::copy(&mut entry, &mut out)
            .with_context(|| format!("failed to extract {}", out_path.display()))?;
        files += 1;
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "video-magica-payload-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn synthetic_payload(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in entries {
            writer.start_file(*name, options).unwrap();
            use std::io::Write;
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn extracts_payload_once_and_marks_ready() {
        let root = temp_dir("extract");
        let dest = root.join("runtime").join("abc123");
        let payload = synthetic_payload(&[
            ("data/profiles/portra.json", b"{\"id\":\"portra\"}"),
            ("data/i18n/en.json", b"{}"),
            ("ffmpeg/ffmpeg.exe", b"MZ-ffmpeg"),
            ("ffmpeg/ffprobe.exe", b"MZ-ffprobe"),
            ("ffmpeg/LICENSE.txt", b"GPL"),
        ]);
        assert!(!is_ready(&dest, "abc123"));
        ensure_extracted(&dest, &payload, "abc123").expect("extract");
        assert!(is_ready(&dest, "abc123"));
        assert_eq!(
            fs::read(dest.join("data/profiles/portra.json")).unwrap(),
            b"{\"id\":\"portra\"}"
        );
        assert_eq!(fs::read(dest.join(".ready")).unwrap(), b"abc123");
        assert!(!root.join("runtime").join(".abc123.tmp-test").exists());

        // A second call with the same payload id must be a no-op even if the
        // archive bytes differ (marker + files already present).
        let other = synthetic_payload(&[("data/profiles/other.json", b"{}")]);
        ensure_extracted(&dest, &other, "abc123").expect("idempotent");
        assert!(dest.join("data/profiles/portra.json").is_file());
        assert!(!dest.join("data/profiles/other.json").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_path_traversal_entries() {
        let root = temp_dir("slip");
        let dest = root.join("out");
        fs::create_dir_all(&dest).unwrap();
        let payload = synthetic_payload(&[("../evil.txt", b"nope")]);
        let err = extract_zip(&payload, &dest).expect_err("must reject traversal");
        assert!(err.to_string().contains("unsafe path"), "{err:#}");
        assert!(!root.join("evil.txt").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn incomplete_extraction_is_not_ready() {
        let root = temp_dir("incomplete");
        let dest = root.join("partial");
        fs::create_dir_all(dest.join("data/profiles")).unwrap();
        fs::write(dest.join(".ready"), "abc").unwrap();
        // ffmpeg/ is missing -> not ready.
        assert!(!is_ready(&dest, "abc"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn payload_metadata_is_consistent() {
        if EMBEDDED_PAYLOAD.is_empty() {
            assert_eq!(PAYLOAD_ID, "dev");
        } else {
            assert!(PAYLOAD_ID.starts_with('b'), "{PAYLOAD_ID}");
            let mut archive = ZipArchive::new(Cursor::new(EMBEDDED_PAYLOAD)).unwrap();
            assert!(
                archive.by_name("ffmpeg/ffmpeg.exe").is_ok() || !cfg!(windows),
                "embedded payload must contain ffmpeg/ffmpeg.exe"
            );
        }
    }

    #[test]
    fn runtime_cache_falls_back_when_first_location_is_unwritable() {
        let root = temp_dir("fallback");
        // A regular file can never act as a directory parent: create_dir_all
        // fails underneath it, which simulates an access-denied location.
        let blocker = root.join("blocked");
        fs::write(&blocker, b"not a directory").unwrap();
        let blocked_runtime = blocker.join("runtime");
        let ok_base = root.join("portable");
        let ok_runtime = ok_base.join("runtime");

        let candidates = vec![
            (blocked_runtime.clone(), blocker.clone()),
            (ok_runtime.clone(), ok_base.clone()),
        ];
        let (parent, base) =
            select_writable_runtime_parent(&candidates).expect("second candidate must be chosen");
        assert_eq!(parent, ok_runtime);
        assert_eq!(base, ok_base);
        assert!(parent.is_dir(), "chosen runtime parent must exist");
        assert!(
            fs::read_dir(&parent).unwrap().next().is_none(),
            "writability probe must clean up after itself"
        );

        // When every candidate fails, every attempted path is reported.
        let all_blocked = vec![
            (blocked_runtime, blocker.clone()),
            (blocker.join("second"), blocker.clone()),
        ];
        let error = select_writable_runtime_parent(&all_blocked).expect_err("must fail");
        assert!(error.contains("blocked"), "{error}");
        assert!(error.contains("second"), "{error}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn writable_first_candidate_is_preferred() {
        let root = temp_dir("prefer");
        let first_base = root.join("override");
        let first_runtime = first_base.join("runtime");
        let second_base = root.join("fallback");
        let second_runtime = second_base.join("runtime");
        let candidates = vec![
            (first_runtime.clone(), first_base.clone()),
            (second_runtime.clone(), second_base.clone()),
        ];
        let (parent, base) =
            select_writable_runtime_parent(&candidates).expect("first candidate must win");
        assert_eq!(parent, first_runtime);
        assert_eq!(base, first_base);
        assert!(!second_runtime.exists(), "fallback must stay untouched");
        let _ = fs::remove_dir_all(&root);
    }
}
