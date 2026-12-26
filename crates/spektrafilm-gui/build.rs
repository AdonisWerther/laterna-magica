use std::env;
use std::path::PathBuf;
use std::process::Command;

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
        let status = Command::new("rc.exe")
            .args(["/nologo", "/fo"])
            .arg(&res)
            .arg("laterna_magica.rc")
            .status();
        if let Ok(s) = status {
            if s.success() {
                println!("cargo:rustc-link-arg={}", res.display());
            }
        }
    }
}
