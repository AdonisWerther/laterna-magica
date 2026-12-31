//! Automatic GitHub Release self-updater for Laterna Magica (`AdonisWerther/laterna-magica`).
//!
//! Security & reliability properties:
//! - Uses OS `curl` (`CREATE_NO_WINDOW` on Windows) so no extra TLS crate is needed on Windows or Android.
//! - Zero-dependency FIPS 180-4 SHA-256 verification against `SHA256SUMS.txt` and/or GitHub API `asset.digest`.
//! - Fails closed when no SHA-256 digest is available or when two digests disagree.
//! - Strictly allows HTTPS downloads from GitHub release hosts for the target repository.
//! - Uses `ZipFile::enclosed_name()` for ZIP-slip protection and skips any `user/` directory in archives.
//! - Stages updates under `user/.app_update/`, preserves `user/` 100% during Windows swap, rolls back on error.

use std::cmp::Ordering;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

pub const LATERNA_GITHUB_REPO: &str = "AdonisWerther/laterna-magica";
pub const CURRENT_APP_VERSION: &str = env!("CARGO_PKG_VERSION");

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// Streaming zero-dependency FIPS 180-4 SHA-256 hasher.
#[derive(Clone)]
pub struct Sha256 {
    state: [u32; 8],
    block: [u8; 64],
    block_len: usize,
    total_len: u64,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    pub fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            block: [0u8; 64],
            block_len: 0,
            total_len: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.block_len > 0 {
            let take = (64 - self.block_len).min(data.len());
            self.block[self.block_len..self.block_len + take].copy_from_slice(&data[..take]);
            self.block_len += take;
            data = &data[take..];
            if self.block_len == 64 {
                let blk = self.block;
                self.compress(&blk);
                self.block_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut blk = [0u8; 64];
            blk.copy_from_slice(&data[..64]);
            self.compress(&blk);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.block[..data.len()].copy_from_slice(data);
            self.block_len = data.len();
        }
    }

    fn compress(&mut self, chunk: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }

    pub fn finalize_bytes(mut self) -> [u8; 32] {
        let bit_len = self.total_len.wrapping_mul(8);
        self.update(&[0x80]);
        if self.block_len > 56 {
            let pad = [0u8; 64];
            let rem = 64 - self.block_len;
            self.update(&pad[..rem]);
        }
        let rem = 56 - self.block_len;
        if rem > 0 {
            let pad = [0u8; 56];
            self.update(&pad[..rem]);
        }
        let len_bytes = bit_len.to_be_bytes();
        self.update(&len_bytes);

        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    pub fn finalize_hex(self) -> String {
        let bytes = self.finalize_bytes();
        let mut s = String::with_capacity(64);
        for b in bytes {
            s.push_str(&format!("{b:02x}"));
        }
        s
    }
}

/// Stream-hash a file on disk and return lowercase 64-character SHA-256 hex digest.
pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file =
        File::open(path).with_context(|| format!("failed to open '{}' for SHA-256", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize_hex())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => compare_prerelease(a, b),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_prerelease(a: &str, b: &str) -> Ordering {
    let mut ia = a.split('.');
    let mut ib = b.split('.');
    loop {
        match (ia.next(), ib.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(pa), Some(pb)) => {
                if pa == pb {
                    continue;
                }
                match (pa.parse::<u64>(), pb.parse::<u64>()) {
                    (Ok(na), Ok(nb)) => return na.cmp(&nb),
                    (Ok(_), Err(_)) => return Ordering::Less,
                    (Err(_), Ok(_)) => return Ordering::Greater,
                    (Err(_), Err(_)) => return pa.cmp(pb),
                }
            }
        }
    }
}

/// Parse a SemVer version string with optional leading `v`/`V`, optional `-pre`, and ignored `+build`.
pub fn parse_semver(raw: &str) -> Option<SemVer> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let no_build = stripped.split('+').next()?.trim();
    let (core, pre) = match no_build.split_once('-') {
        Some((c, p)) if !p.trim().is_empty() => (c, Some(p.trim().to_string())),
        Some((c, _)) => (c, None),
        None => (no_build, None),
    };
    let mut parts = core.split('.');
    let major: u64 = parts.next()?.parse().ok()?;
    let minor: u64 = parts.next().unwrap_or("0").parse().ok()?;
    let patch: u64 = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(SemVer {
        major,
        minor,
        patch,
        pre,
    })
}

/// Return true strictly when `candidate` parses as a newer SemVer than `current`.
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppReleaseAsset {
    pub name: String,
    pub download_url: String,
    pub size: u64,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppReleaseInfo {
    pub repo: String,
    pub tag_name: String,
    pub version: String,
    pub name: String,
    pub published_at: String,
    pub html_url: String,
    pub body: String,
    pub win64_zip: Option<AppReleaseAsset>,
    pub android_apk: Option<AppReleaseAsset>,
    pub sha256sums_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StagedAppUpdate {
    pub version: String,
    pub tag_name: String,
    pub staged_dir: PathBuf,
    pub update_root: PathBuf,
    pub sha256: String,
    pub release_url: String,
    pub release_notes: String,
}

fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn parse_digest_field(val: Option<&serde_json::Value>) -> Option<String> {
    let raw = val?.as_str()?.trim();
    let hex = raw
        .strip_prefix("sha256:")
        .or_else(|| raw.strip_prefix("SHA256:"))
        .unwrap_or(raw)
        .trim();
    is_valid_sha256_hex(hex).then(|| hex.to_ascii_lowercase())
}

/// Parse GitHub REST `/releases/latest` JSON into [`AppReleaseInfo`].
pub fn parse_github_release_json(repo: &str, json_str: &str) -> Result<AppReleaseInfo> {
    let val: serde_json::Value =
        serde_json::from_str(json_str).context("invalid GitHub release JSON")?;
    if val.get("draft").and_then(|v| v.as_bool()).unwrap_or(false) {
        bail!("GitHub release is a draft");
    }
    if val.get("prerelease").and_then(|v| v.as_bool()).unwrap_or(false) {
        bail!("GitHub release is a prerelease");
    }
    let tag_name = val
        .get("tag_name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .context("GitHub release JSON missing tag_name")?
        .to_string();
    let version = tag_name
        .strip_prefix('v')
        .or_else(|| tag_name.strip_prefix('V'))
        .unwrap_or(&tag_name)
        .to_string();
    let name = val
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&tag_name)
        .to_string();
    let published_at = val
        .get("published_at")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let html_url = val
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let body = val
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let mut win64_zip = None;
    let mut android_apk = None;
    let mut sha256sums_url = None;

    if let Some(assets) = val.get("assets").and_then(|v| v.as_array()) {
        for asset in assets {
            let Some(aname) = asset.get("name").and_then(|v| v.as_str()) else {
                continue;
            };
            let Some(url) = asset.get("browser_download_url").and_then(|v| v.as_str()) else {
                continue;
            };
            let size = asset.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
            let sha256 = parse_digest_field(asset.get("digest"));
            let lower = aname.to_ascii_lowercase();
            if lower == "sha256sums.txt" {
                sha256sums_url = Some(url.to_string());
            } else if lower.ends_with("-win64-portable.zip") {
                win64_zip = Some(AppReleaseAsset {
                    name: aname.to_string(),
                    download_url: url.to_string(),
                    size,
                    sha256,
                });
            } else if lower.ends_with("-android-arm64.apk") {
                android_apk = Some(AppReleaseAsset {
                    name: aname.to_string(),
                    download_url: url.to_string(),
                    size,
                    sha256,
                });
            }
        }
    }

    Ok(AppReleaseInfo {
        repo: repo.to_string(),
        tag_name,
        version,
        name,
        published_at,
        html_url,
        body,
        win64_zip,
        android_apk,
        sha256sums_url,
    })
}

/// Extract the SHA-256 hex digest for `filename` from a `sha256sum` text manifest.
pub fn parse_sha256sums(text: &str, filename: &str) -> Option<String> {
    let want = Path::new(filename)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(filename)
        .to_ascii_lowercase();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let digest = parts.next()?.trim();
        if !is_valid_sha256_hex(digest) {
            continue;
        }
        let rest = parts.next()?.trim();
        let entry_name = rest.strip_prefix('*').unwrap_or(rest).trim();
        let base = entry_name
            .replace('\\', "/")
            .rsplit('/')
            .next()
            .unwrap_or(entry_name)
            .to_ascii_lowercase();
        if base == want {
            return Some(digest.to_ascii_lowercase());
        }
    }
    None
}

/// Strictly validate that an update URL uses HTTPS on GitHub hosts for `repo`.
pub fn is_allowed_github_url(url: &str, repo: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let (host, path) = match rest.split_once('/') {
        Some((h, p)) => (h.to_ascii_lowercase(), p),
        None => return false,
    };
    let repo_lower = repo.to_ascii_lowercase();
    let path_lower = path.to_ascii_lowercase();
    if host == "github.com" {
        path_lower.starts_with(&format!("{repo_lower}/"))
    } else if host == "api.github.com" {
        path_lower.starts_with(&format!("repos/{repo_lower}/"))
    } else {
        host == "objects.githubusercontent.com"
            || host == "release-assets.githubusercontent.com"
    }
}

fn is_safe_repo(repo: &str) -> bool {
    let parts: Vec<&str> = repo.split('/').collect();
    parts.len() == 2
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        })
}

fn curl_bin() -> &'static str {
    if cfg!(windows) { "curl.exe" } else { "curl" }
}

fn hidden_curl_command() -> Command {
    let mut cmd = Command::new(curl_bin());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn http_get_text(url: &str, timeout_secs: u32) -> Result<String> {
    let ua = format!("LaternaMagica/{CURRENT_APP_VERSION}");
    let out = hidden_curl_command()
        .args([
            "-fsSL",
            "--connect-timeout",
            "10",
            "--max-time",
            &timeout_secs.to_string(),
            "-H",
            &format!("User-Agent: {ua}"),
            "-H",
            "Accept: application/vnd.github+json",
            url,
        ])
        .output()
        .context("curl could not be started")?;
    if !out.status.success() {
        bail!(
            "HTTP request failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

pub fn current_install_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

/// Returns true only for portable Windows installations (not Cargo `target/debug` or `target/release`).
pub fn is_portable_windows_install(dir: &Path) -> bool {
    if !dir.join("data").join("profiles").is_dir() || !dir.join("LaternaMagica.exe").is_file() {
        return false;
    }
    let norm = dir.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    !(norm.ends_with("/target/debug")
        || norm.ends_with("/target/release")
        || norm.contains("/target/debug/")
        || norm.contains("/target/release/"))
}

pub fn app_update_root(user_dir: &Path) -> PathBuf {
    user_dir.join(".app_update")
}

/// Load a previously staged update manifest if newer than `current_version`; clean up stale caches.
pub fn load_staged_update(user_dir: &Path, current_version: &str) -> Option<StagedAppUpdate> {
    let root = app_update_root(user_dir);
    let manifest_path = root.join("staged_manifest.json");
    let raw = fs::read_to_string(&manifest_path).ok()?;
    let staged: StagedAppUpdate = serde_json::from_str(&raw).ok()?;
    if !is_newer_version(current_version, &staged.version) {
        let _ = fs::remove_dir_all(&root);
        return None;
    }
    if !staged.staged_dir.join("LaternaMagica.exe").is_file() {
        let _ = fs::remove_dir_all(&root);
        return None;
    }
    Some(staged)
}

/// Fetch metadata for the latest published GitHub release of `repo`.
pub fn fetch_latest_app_release(repo: &str) -> Result<AppReleaseInfo> {
    if !is_safe_repo(repo) {
        bail!("invalid GitHub repository name: '{repo}'");
    }
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let body = http_get_text(&url, 20)?;
    parse_github_release_json(repo, &body)
}

/// Check if a newer published GitHub release exists relative to `current_version`.
pub fn check_latest_app_release(
    repo: &str,
    current_version: &str,
) -> Result<Option<AppReleaseInfo>> {
    let rel = fetch_latest_app_release(repo)?;
    if is_newer_version(current_version, &rel.version) {
        Ok(Some(rel))
    } else {
        Ok(None)
    }
}

/// Safely extract a portable Laterna Magica ZIP into `staged_dir`:
/// - Protects against ZIP-slip via `enclosed_name()`.
/// - Strips a single common top-level wrapper folder (e.g. `LaternaMagica-v1.0.4-win64/`).
/// - Skips any entry under top-level `user/` so user data is never overwritten.
/// - Validates presence of `LaternaMagica.exe` and `data/profiles/*.json`.
pub fn extract_and_validate_portable_zip(zip_path: &Path, staged_dir: &Path) -> Result<()> {
    let file = File::open(zip_path)
        .with_context(|| format!("failed to open update ZIP '{}'", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(file).context("invalid update ZIP archive")?;

    // Check every entry path for safety and detect a single common top-level wrapper folder.
    let mut common_root: Option<String> = None;
    let mut can_strip_root = true;
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        let Some(safe_path) = entry.enclosed_name() else {
            bail!("update archive contains unsafe path entry: '{}'", entry.name());
        };
        let mut comps = safe_path.components();
        let Some(Component::Normal(first)) = comps.next() else {
            continue;
        };
        let first_s = first.to_string_lossy().to_string();
        if comps.next().is_none() && !entry.is_dir() {
            can_strip_root = false;
        }
        match &common_root {
            None => common_root = Some(first_s),
            Some(prev) if prev == &first_s => {}
            Some(_) => can_strip_root = false,
        }
    }
    let strip_prefix = if can_strip_root { common_root } else { None };

    let _ = fs::remove_dir_all(staged_dir);
    fs::create_dir_all(staged_dir)?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let Some(safe_path) = entry.enclosed_name() else {
            bail!("update archive contains unsafe path entry: '{}'", entry.name());
        };
        let rel = if let Some(ref prefix) = strip_prefix {
            match safe_path.strip_prefix(prefix) {
                Ok(p) => p.to_path_buf(),
                Err(_) => continue,
            }
        } else {
            safe_path
        };
        if rel.as_os_str().is_empty() {
            continue;
        }
        // Strictly skip top-level `user/` so presets, LUTs, theme, and overlays are never touched.
        if let Some(Component::Normal(top)) = rel.components().next() {
            if top.to_string_lossy().eq_ignore_ascii_case("user") {
                continue;
            }
        }
        let dest = staged_dir.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&dest)?;
        } else {
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = File::create(&dest)?;
            io::copy(&mut entry, &mut out)?;
        }
    }

    if !staged_dir.join("LaternaMagica.exe").is_file() {
        let _ = fs::remove_dir_all(staged_dir);
        bail!("staged update missing LaternaMagica.exe");
    }
    let profiles_dir = staged_dir.join("data").join("profiles");
    let has_profile = profiles_dir.is_dir()
        && fs::read_dir(&profiles_dir)
            .ok()
            .is_some_and(|rd| {
                rd.flatten().any(|e| {
                    e.path()
                        .extension()
                        .and_then(|s| s.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
                })
            });
    if !has_profile {
        let _ = fs::remove_dir_all(staged_dir);
        bail!("staged update missing data/profiles/*.json");
    }
    Ok(())
}

/// Download, SHA-256 verify, and extract a Windows portable update into `user_dir/.app_update/`.
pub fn download_and_stage_windows_update(
    release: &AppReleaseInfo,
    user_dir: &Path,
    cancel: Option<&AtomicBool>,
    progress: impl Fn(f32),
) -> Result<StagedAppUpdate> {
    let asset = release
        .win64_zip
        .as_ref()
        .context("release does not contain a Windows portable ZIP asset")?;
    if !is_allowed_github_url(&asset.download_url, &release.repo) {
        bail!("disallowed update download URL: {}", asset.download_url);
    }

    // Resolve SHA-256 from SHA256SUMS.txt and/or GitHub API asset.digest (fail closed).
    let mut from_sums: Option<String> = None;
    if let Some(ref sums_url) = release.sha256sums_url {
        if is_allowed_github_url(sums_url, &release.repo) {
            if let Ok(sums_text) = http_get_text(sums_url, 20) {
                from_sums = parse_sha256sums(&sums_text, &asset.name);
            }
        }
    }
    let from_api = asset
        .sha256
        .as_deref()
        .filter(|s| is_valid_sha256_hex(s))
        .map(|s| s.to_ascii_lowercase());

    let expected_sha = match (from_sums, from_api) {
        (Some(a), Some(b)) if a != b => {
            bail!("SHA-256 mismatch between SHA256SUMS.txt ({a}) and GitHub asset digest ({b})");
        }
        (Some(a), _) => a,
        (None, Some(b)) => b,
        (None, None) => bail!("release does not provide a SHA-256 digest for {}", asset.name),
    };

    let update_root = app_update_root(user_dir);
    fs::create_dir_all(&update_root)?;
    let part_path = update_root.join(format!("{}.part", asset.name));
    let _ = fs::remove_file(&part_path);
    let staged_dir = update_root.join("staged");

    let ua = format!("LaternaMagica/{CURRENT_APP_VERSION}");
    let mut child = hidden_curl_command()
        .args([
            "-fsSL",
            "--connect-timeout",
            "20",
            "--max-time",
            "600",
            "--retry",
            "2",
            "-H",
            &format!("User-Agent: {ua}"),
            "-o",
            &part_path.to_string_lossy(),
            &asset.download_url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .context("failed to launch curl for update download")?;

    let expected_size = asset.size.max(1) as f32;
    let status = loop {
        if cancel.is_some_and(|c| c.load(AtomicOrdering::Relaxed)) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(&part_path);
            bail!("app update download cancelled");
        }
        if let Ok(meta) = fs::metadata(&part_path) {
            let frac = (meta.len() as f32 / expected_size).clamp(0.0, 1.0) * 0.85;
            progress(frac);
        }
        if let Some(st) = child.try_wait()? {
            break st;
        }
        std::thread::sleep(Duration::from_millis(120));
    };

    if !status.success() {
        let mut stderr = String::new();
        if let Some(mut s) = child.stderr.take() {
            let _ = s.read_to_string(&mut stderr);
        }
        let _ = fs::remove_file(&part_path);
        bail!("update download failed ({status}): {}", stderr.trim());
    }

    progress(0.90);
    let actual_sha = sha256_file(&part_path)?;
    if actual_sha != expected_sha {
        let _ = fs::remove_file(&part_path);
        bail!("SHA-256 verification failed: expected {expected_sha}, got {actual_sha}");
    }

    progress(0.96);
    if let Err(e) = extract_and_validate_portable_zip(&part_path, &staged_dir) {
        let _ = fs::remove_file(&part_path);
        return Err(e);
    }
    let _ = fs::remove_file(&part_path);

    let staged = StagedAppUpdate {
        version: release.version.clone(),
        tag_name: release.tag_name.clone(),
        staged_dir,
        update_root: update_root.clone(),
        sha256: actual_sha,
        release_url: release.html_url.clone(),
        release_notes: release.body.clone(),
    };
    let manifest_path = update_root.join("staged_manifest.json");
    let mut f = File::create(&manifest_path)?;
    f.write_all(serde_json::to_string_pretty(&staged)?.as_bytes())?;
    progress(1.0);
    Ok(staged)
}

/// Pure-ASCII PowerShell 5.1 script that swaps the portable install directory atomically
/// while preserving `user/` completely and rolling back automatically on any failure.
pub fn build_windows_apply_script() -> &'static str {
    r#"param(
    [int]$OldPid,
    [string]$InstallDir,
    [string]$StagedDir,
    [string]$UpdateRoot,
    [string]$ExeName,
    [string]$OldVersion,
    [string]$NewVersion,
    [switch]$NoRelaunch
)

$ErrorActionPreference = 'Stop'
$backupDir = Join-Path $InstallDir '.update_backup'
$userDir = Join-Path $InstallDir 'user'
$exePath = Join-Path $InstallDir $ExeName
$logOk = Join-Path $userDir 'last_app_update.log'
$logErr = Join-Path $userDir 'last_app_update_error.log'

if (-not (Test-Path $userDir)) {
    New-Item -ItemType Directory -Force -Path $userDir | Out-Null
}

function Should-Skip([string]$name) {
    $l = $name.ToLowerInvariant()
    return ($l -eq 'user' -or $l -eq '.update_backup')
}

# Wait up to 30 s for old process to exit
if ($OldPid -gt 0) {
    for ($i = 0; $i -lt 120; $i++) {
        $p = Get-Process -Id $OldPid -ErrorAction SilentlyContinue
        if (-not $p) { break }
        Start-Sleep -Milliseconds 250
    }
}

# Verify target executable is writable (handles delayed handle release / AV scan)
if (Test-Path $exePath) {
    $writable = $false
    for ($i = 0; $i -lt 15; $i++) {
        try {
            $fs = [System.IO.File]::Open($exePath, 'Open', 'ReadWrite', 'None')
            $fs.Close()
            $writable = $true
            break
        } catch {
            Start-Sleep -Milliseconds 250
        }
    }
    if (-not $writable) {
        $msg = "Target executable remained locked: $exePath"
        [System.IO.File]::WriteAllText($logErr, $msg, [System.Text.UTF8Encoding]::new($false))
        exit 2
    }
}

$backedUp = @()
try {
    if (Test-Path $backupDir) {
        Remove-Item -Recurse -Force $backupDir
    }
    New-Item -ItemType Directory -Force -Path $backupDir | Out-Null

    $stagedItems = Get-ChildItem -Path $StagedDir -Force | Where-Object { -not (Should-Skip $_.Name) }
    if ($stagedItems.Count -eq 0) {
        throw "Staged directory is empty: $StagedDir"
    }

    foreach ($item in $stagedItems) {
        $dst = Join-Path $InstallDir $item.Name
        if (Test-Path $dst) {
            $bak = Join-Path $backupDir $item.Name
            try {
                Move-Item -Path $dst -Destination $bak -Force
            } catch {
                Copy-Item -Path $dst -Destination $bak -Recurse -Force
                Remove-Item -Path $dst -Recurse -Force
            }
            $backedUp += $item.Name
        }
    }

    foreach ($item in $stagedItems) {
        $dst = Join-Path $InstallDir $item.Name
        try {
            Move-Item -Path $item.FullName -Destination $dst -Force
        } catch {
            Copy-Item -Path $item.FullName -Destination $dst -Recurse -Force
        }
    }

    if (Test-Path $backupDir) {
        Remove-Item -Recurse -Force $backupDir -ErrorAction SilentlyContinue
    }
    if ($UpdateRoot -and (Test-Path $UpdateRoot)) {
        Remove-Item -Recurse -Force $UpdateRoot -ErrorAction SilentlyContinue
    }

    $ts = (Get-Date).ToUniversalTime().ToString('o')
    $okMsg = "Updated Laterna Magica $OldVersion -> $NewVersion at $ts`r`nInstallDir: $InstallDir`r`n"
    [System.IO.File]::WriteAllText($logOk, $okMsg, [System.Text.UTF8Encoding]::new($false))

    if (-not $NoRelaunch -and (Test-Path $exePath)) {
        Start-Process -FilePath $exePath -WorkingDirectory $InstallDir
    }
} catch {
    $errMsg = "Update $OldVersion -> $NewVersion failed: $($_.Exception.Message)`r`n"
    foreach ($name in $backedUp) {
        $bak = Join-Path $backupDir $name
        $dst = Join-Path $InstallDir $name
        if (Test-Path $bak) {
            try {
                if (Test-Path $dst) { Remove-Item -Path $dst -Recurse -Force -ErrorAction SilentlyContinue }
                Move-Item -Path $bak -Destination $dst -Force
            } catch {
                try { Copy-Item -Path $bak -Destination $dst -Recurse -Force } catch {}
            }
        }
    }
    if (Test-Path $backupDir) {
        Remove-Item -Recurse -Force $backupDir -ErrorAction SilentlyContinue
    }
    [System.IO.File]::WriteAllText($logErr, $errMsg, [System.Text.UTF8Encoding]::new($false))
    exit 1
} finally {
    if ($PSCommandPath -and (Test-Path $PSCommandPath)) {
        Remove-Item -Force $PSCommandPath -ErrorAction SilentlyContinue
    }
}
"#
}

/// Launch the detached PowerShell 5.1 swap-and-restart helper for a staged portable Windows update.
pub fn launch_windows_update_and_exit(
    staged: &StagedAppUpdate,
    install_dir: &Path,
    old_version: &str,
) -> Result<()> {
    if !staged.staged_dir.join("LaternaMagica.exe").is_file() {
        bail!(
            "staged update missing LaternaMagica.exe at {}",
            staged.staged_dir.display()
        );
    }
    if !is_portable_windows_install(install_dir) {
        bail!(
            "in-place self-update only runs on portable Windows installs ({})",
            install_dir.display()
        );
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let pid = std::process::id();
        let script_path =
            std::env::temp_dir().join(format!("laterna_magica_apply_update_{pid}.ps1"));
        fs::write(&script_path, build_windows_apply_script())
            .with_context(|| format!("failed to write update script {}", script_path.display()))?;
        Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-WindowStyle",
                "Hidden",
                "-File",
            ])
            .arg(&script_path)
            .args(["-OldPid", &pid.to_string(), "-InstallDir"])
            .arg(install_dir)
            .arg("-StagedDir")
            .arg(&staged.staged_dir)
            .arg("-UpdateRoot")
            .arg(&staged.update_root)
            .args([
                "-ExeName",
                "LaternaMagica.exe",
                "-OldVersion",
                old_version,
                "-NewVersion",
                &staged.version,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("failed to launch PowerShell update helper")?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (staged, install_dir, old_version);
        bail!("automatic in-place restart update is only supported on Windows portable installs")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    #[test]
    fn sha256_matches_nist_vectors_and_file_hash() {
        let mut h = Sha256::new();
        assert_eq!(
            h.clone().finalize_hex(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        h.update(b"abc");
        assert_eq!(
            h.finalize_hex(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let mut h2 = Sha256::new();
        h2.update(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq");
        assert_eq!(
            h2.finalize_hex(),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );

        let tmp = std::env::temp_dir().join(format!("lm_sha256_test_{}.bin", std::process::id()));
        fs::write(&tmp, b"abc").unwrap();
        assert_eq!(
            sha256_file(&tmp).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn semver_parsing_and_comparison_edge_cases() {
        assert!(is_newer_version("1.0.3", "v1.0.4"));
        assert!(is_newer_version("1.0.3", "1.1.0"));
        assert!(is_newer_version("1.0.3", "2.0.0"));
        assert!(!is_newer_version("1.0.3", "v1.0.3"));
        assert!(!is_newer_version("1.0.3", "1.0.2"));
        assert!(is_newer_version("1.0.3-beta.1", "1.0.3"));
        assert!(!is_newer_version("1.0.3", "1.0.3-rc.1"));
        assert!(is_newer_version("1.0.3-beta.2", "1.0.3-beta.10"));
        assert!(!is_newer_version("1.0.3+build.1", "1.0.3+build.2"));
        assert!(parse_semver("not-a-version").is_none());
    }

    #[test]
    fn parse_github_release_fixture_sha256sums_and_url_allowlist() {
        let fixture = r#"{
            "tag_name": "v1.0.1",
            "name": "Laterna Magica v1.0.1",
            "published_at": "2026-12-28T11:04:01Z",
            "html_url": "https://github.com/AdonisWerther/laterna-magica/releases/tag/v1.0.1",
            "body": "Release notes here",
            "assets": [
                {
                    "name": "LaternaMagica-v1.0.1-android-arm64.apk",
                    "size": 76491591,
                    "digest": "sha256:5dca3d0e86349a059fec44828f898a6c055aa8552cca8535cd2d4570d21ae697",
                    "browser_download_url": "https://github.com/AdonisWerther/laterna-magica/releases/download/v1.0.1/LaternaMagica-v1.0.1-android-arm64.apk"
                },
                {
                    "name": "LaternaMagica-v1.0.1-win64-portable.zip",
                    "size": 40548772,
                    "digest": "sha256:fca9de266df5dc4adda71e50c2f9797b264741d22645e73dd59647c63496e728",
                    "browser_download_url": "https://github.com/AdonisWerther/laterna-magica/releases/download/v1.0.1/LaternaMagica-v1.0.1-win64-portable.zip"
                },
                {
                    "name": "SHA256SUMS.txt",
                    "size": 211,
                    "digest": "sha256:8dcaf99714cae1225e3d1e3c9ea1c11b5f4c3c0563e10275715a4aa55604d364",
                    "browser_download_url": "https://github.com/AdonisWerther/laterna-magica/releases/download/v1.0.1/SHA256SUMS.txt"
                }
            ]
        }"#;
        let info = parse_github_release_json(LATERNA_GITHUB_REPO, fixture).unwrap();
        assert_eq!(info.version, "1.0.1");
        let win = info.win64_zip.unwrap();
        assert_eq!(win.name, "LaternaMagica-v1.0.1-win64-portable.zip");
        assert_eq!(
            win.sha256.as_deref(),
            Some("fca9de266df5dc4adda71e50c2f9797b264741d22645e73dd59647c63496e728")
        );
        assert!(info.android_apk.is_some());
        assert!(info.sha256sums_url.is_some());

        let sums = "fca9de266df5dc4adda71e50c2f9797b264741d22645e73dd59647c63496e728 *LaternaMagica-v1.0.1-win64-portable.zip\n";
        assert_eq!(
            parse_sha256sums(sums, "LaternaMagica-v1.0.1-win64-portable.zip").as_deref(),
            Some("fca9de266df5dc4adda71e50c2f9797b264741d22645e73dd59647c63496e728")
        );

        assert!(is_allowed_github_url(&win.download_url, LATERNA_GITHUB_REPO));
        assert!(is_allowed_github_url(
            "https://objects.githubusercontent.com/abc/file.zip",
            LATERNA_GITHUB_REPO
        ));
        assert!(!is_allowed_github_url(
            "http://github.com/AdonisWerther/laterna-magica/releases/download/v1.0.1/a.zip",
            LATERNA_GITHUB_REPO
        ));
        assert!(!is_allowed_github_url(
            "https://evil.example.com/LaternaMagica.zip",
            LATERNA_GITHUB_REPO
        ));
        assert!(!is_allowed_github_url(
            "https://github.com/other/repo/releases/download/v1/a.zip",
            LATERNA_GITHUB_REPO
        ));
    }

    #[test]
    fn extract_strips_wrapper_skips_user_and_rejects_zip_slip() {
        let tmp = std::env::temp_dir().join(format!("lm_zip_upd_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let good_zip = tmp.join("good.zip");
        {
            let f = File::create(&good_zip).unwrap();
            let mut z = ZipWriter::new(f);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            z.start_file("LaternaMagica-v1.0.4-win64/LaternaMagica.exe", opts)
                .unwrap();
            z.write_all(b"NEW_EXE").unwrap();
            z.start_file("LaternaMagica-v1.0.4-win64/data/profiles/kodak_portra_400.json", opts)
                .unwrap();
            z.write_all(b"{}").unwrap();
            z.start_file("LaternaMagica-v1.0.4-win64/user/ui_theme.json", opts)
                .unwrap();
            z.write_all(b"SHOULD_BE_SKIPPED").unwrap();
            z.finish().unwrap();
        }
        let staged = tmp.join("staged");
        extract_and_validate_portable_zip(&good_zip, &staged).unwrap();
        assert_eq!(fs::read_to_string(staged.join("LaternaMagica.exe")).unwrap(), "NEW_EXE");
        assert!(staged.join("data/profiles/kodak_portra_400.json").is_file());
        assert!(!staged.join("user").exists(), "user/ must never be extracted");

        let slip_zip = tmp.join("slip.zip");
        {
            let f = File::create(&slip_zip).unwrap();
            let mut z = ZipWriter::new(f);
            let opts = SimpleFileOptions::default();
            z.start_file("../escape.txt", opts).unwrap();
            z.write_all(b"evil").unwrap();
            z.finish().unwrap();
        }
        assert!(extract_and_validate_portable_zip(&slip_zip, &tmp.join("staged_slip")).is_err());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[cfg(windows)]
    #[test]
    fn windows_swap_script_replaces_app_preserves_user_and_cleans_up() {
        let tmp = std::env::temp_dir().join(format!("lm_swap_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let install = tmp.join("install");
        let update_root = install.join("user").join(".app_update");
        let staged = update_root.join("staged");
        fs::create_dir_all(install.join("data/profiles")).unwrap();
        fs::create_dir_all(install.join("user/presets")).unwrap();
        fs::create_dir_all(staged.join("data/profiles")).unwrap();

        fs::write(install.join("LaternaMagica.exe"), b"OLD_BIN").unwrap();
        fs::write(install.join("data/profiles/a.json"), b"OLD_PROF").unwrap();
        fs::write(install.join("user/presets/my_look.sfrecipe.json"), b"KEEP_ME").unwrap();
        fs::write(install.join("user/ui_theme.json"), b"KEEP_THEME").unwrap();

        fs::write(staged.join("LaternaMagica.exe"), b"NEW_BIN").unwrap();
        fs::write(staged.join("data/profiles/a.json"), b"NEW_PROF").unwrap();
        fs::write(staged.join("data/profiles/b.json"), b"EXTRA_PROF").unwrap();

        let script = tmp.join("apply_test.ps1");
        fs::write(&script, build_windows_apply_script()).unwrap();

        let status = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(&script)
            .args(["-OldPid", "0", "-InstallDir"])
            .arg(&install)
            .arg("-StagedDir")
            .arg(&staged)
            .arg("-UpdateRoot")
            .arg(&update_root)
            .args([
                "-ExeName",
                "LaternaMagica.exe",
                "-OldVersion",
                "1.0.3",
                "-NewVersion",
                "1.0.4",
                "-NoRelaunch",
            ])
            .status()
            .expect("run swap script");
        assert!(status.success(), "swap script failed: {status}");
        assert_eq!(fs::read_to_string(install.join("LaternaMagica.exe")).unwrap(), "NEW_BIN");
        assert_eq!(fs::read_to_string(install.join("data/profiles/a.json")).unwrap(), "NEW_PROF");
        assert_eq!(fs::read_to_string(install.join("data/profiles/b.json")).unwrap(), "EXTRA_PROF");
        assert_eq!(
            fs::read_to_string(install.join("user/presets/my_look.sfrecipe.json")).unwrap(),
            "KEEP_ME"
        );
        assert_eq!(
            fs::read_to_string(install.join("user/ui_theme.json")).unwrap(),
            "KEEP_THEME"
        );
        assert!(!install.join(".update_backup").exists());
        assert!(!update_root.exists());
        assert!(install.join("user/last_app_update.log").is_file());

        let _ = fs::remove_dir_all(&tmp);
    }
}
