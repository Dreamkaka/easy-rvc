use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let icon_src = manifest_dir.join("assets").join("icon.ico");
    if !icon_src.exists() {
        println!("cargo:warning=assets/icon.ico not found; skipping Windows icon embedding");
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let icon_copy = out_dir.join("icon.ico");
    fs::copy(&icon_src, &icon_copy).expect("copy assets/icon.ico to OUT_DIR");

    let rc_file = out_dir.join("app.rc");
    fs::write(&rc_file, "1 ICON \"icon.ico\"\r\n").expect("write app.rc");

    let res_file = out_dir.join("app.res");
    let rc_exe = find_rc_exe().expect(
        "Windows SDK rc.exe not found; ensure Windows SDK x64 bin directory is installed or on PATH",
    );

    let status = Command::new(&rc_exe)
        .current_dir(&out_dir)
        .args(["/nologo", "/fo", "app.res", "app.rc"])
        .status()
        .unwrap_or_else(|err| panic!("failed to run {}: {err}", rc_exe.display()));
    assert!(
        status.success(),
        "rc.exe failed to compile Windows icon resource (exit: {status})"
    );

    println!(
        "cargo:rustc-link-arg-bin=easy-rvc={}",
        res_file.display()
    );
}

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(path) = env::var("PATH") {
        for dir in env::split_paths(&path) {
            let candidate = dir.join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    let arch_dir = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86") => "x86",
        _ => "x64",
    };

    let kit_roots = [
        Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin"),
        Path::new(r"C:\Program Files\Windows Kits\10\bin"),
    ];
    let mut versions: Vec<PathBuf> = Vec::new();
    for root in kit_roots {
        if let Ok(entries) = fs::read_dir(root) {
            for entry in entries.flatten() {
                let candidate = entry.path().join(arch_dir).join("rc.exe");
                if candidate.is_file() {
                    versions.push(candidate);
                }
            }
        }
    }
    versions.sort();
    versions.pop()
}
