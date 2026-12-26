use std::env;
use std::path::PathBuf;
use std::process::Command;

fn find_windows_sdk_rc() -> Option<PathBuf> {
    let kits_root = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let entries = std::fs::read_dir(&kits_root).ok()?;
    let mut versions: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    versions.sort();
    for dir in versions.into_iter().rev() {
        let rc = dir.join("x64").join("rc.exe");
        if rc.is_file() {
            return Some(rc);
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=laterna_magica.rc");
    println!("cargo:rerun-if-changed=../../assets/icon/laterna_magica.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_env == "gnu" {
        let obj = out_dir.join("laterna_magica_icon.o");
        let status = Command::new("windres")
            .args(["laterna_magica.rc", "-O", "coff", "-o"])
            .arg(&obj)
            .status();
        match status {
            Ok(s) if s.success() => {
                println!("cargo:rustc-link-arg={}", obj.display());
            }
            Ok(s) => {
                println!("cargo:warning=windres exited with {s}; building without embedded .ico");
            }
            Err(e) => {
                println!("cargo:warning=windres not available ({e}); building without embedded .ico");
            }
        }
    } else if target_env == "msvc" {
        let res = out_dir.join("laterna_magica_icon.res");
        let rc_bin = find_windows_sdk_rc().unwrap_or_else(|| PathBuf::from("rc.exe"));
        let status = Command::new(&rc_bin)
            .args(["/nologo", "/fo"])
            .arg(&res)
            .arg("laterna_magica.rc")
            .status();
        match status {
            Ok(s) if s.success() => {
                println!("cargo:rustc-link-arg={}", res.display());
            }
            Ok(s) => {
                println!(
                    "cargo:warning=rc.exe ({}) exited with {s}; building without embedded .ico",
                    rc_bin.display()
                );
            }
            Err(e) => {
                println!(
                    "cargo:warning=rc.exe ({}) not available ({e}); building without embedded .ico",
                    rc_bin.display()
                );
            }
        }
    }
}
