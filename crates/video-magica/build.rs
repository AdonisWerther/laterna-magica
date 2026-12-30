use std::env;
use std::fs;
use std::path::PathBuf;

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

/// Resolve the payload archive to embed:
/// 1. explicit `VIDEO_MAGICA_PAYLOAD_ZIP` (any profile),
/// 2. `../../packaging/video-magica/payload.zip` for release builds when present,
/// 3. none (development fallback: repo `data/` + locally discovered FFmpeg).
fn payload_zip() -> Option<PathBuf> {
    if let Some(path) = env::var_os("VIDEO_MAGICA_PAYLOAD_ZIP").map(PathBuf::from) {
        if path.is_file() {
            return Some(path);
        }
    }
    if env::var("PROFILE").ok().as_deref() == Some("release") {
        let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").ok()?);
        let default = manifest_dir
            .join("..")
            .join("..")
            .join("packaging")
            .join("video-magica")
            .join("payload.zip");
        if default.is_file() {
            return Some(default);
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-env-changed=VIDEO_MAGICA_PAYLOAD_ZIP");
    println!("cargo:rerun-if-changed=build.rs");
    let default_zip = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("manifest dir"))
        .join("..")
        .join("..")
        .join("packaging")
        .join("video-magica")
        .join("payload.zip");
    println!("cargo:rerun-if-changed={}", default_zip.display());

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR is set by cargo"));
    let empty = out_dir.join("payload-empty.zip");
    match payload_zip() {
        Some(path) => {
            let absolute = path.canonicalize().unwrap_or(path);
            println!("cargo:rerun-if-changed={}", absolute.display());
            let bytes = fs::read(&absolute).expect("failed to read VIDEO_MAGICA_PAYLOAD_ZIP");
            let id = format!("b{:016x}", fnv1a64(&bytes));
            let path_str = absolute.to_string_lossy().replace('\\', "/");
            println!("cargo:rustc-env=VIDEO_MAGICA_PAYLOAD_PATH={path_str}");
            println!("cargo:rustc-env=VIDEO_MAGICA_PAYLOAD_ID={id}");
        }
        None => {
            fs::write(&empty, []).expect("failed to write empty payload placeholder");
            let path_str = empty.to_string_lossy().replace('\\', "/");
            println!("cargo:rustc-env=VIDEO_MAGICA_PAYLOAD_PATH={path_str}");
            println!("cargo:rustc-env=VIDEO_MAGICA_PAYLOAD_ID=dev");
        }
    }
}
