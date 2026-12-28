use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=src/window.c");
    println!("cargo:rerun-if-changed=src/d3d2_gpu.c");
    if env::var_os("CARGO_FEATURE_D3D2_GPU_TEST").is_some() {
        build_library("d3d2_gpu", "src/d3d2_gpu.c", &["egl", "glesv2"]);
    }
    if env::var_os("CARGO_FEATURE_INTERACTIVE").is_some() {
        build_library("window", "src/window.c", &["sdl2"]);
    }
}

fn build_library(name: &str, source: &str, packages: &[&str]) {
    let config = Command::new("pkg-config")
        .args(["--cflags", "--libs"])
        .args(packages)
        .output()
        .expect("interactive builds require pkg-config and SDL2 development files");
    assert!(
        config.status.success(),
        "SDL2 development files not found: {}",
        String::from_utf8_lossy(&config.stderr)
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let object = out.join(format!("{name}.o"));
    let archive = out.join(format!("librecoil_{name}.a"));
    let flags = String::from_utf8(config.stdout).unwrap();
    // Cargo's target applies to Rust, not to a manually invoked host C compiler.
    let target = env::var("TARGET").unwrap_or_default();
    let host = env::var("HOST").unwrap_or_default();
    let architecture_flags: &[&str] = if target.starts_with("i686-")
        && host.starts_with("x86_64-")
    {
        &["-m32"]
    } else {
        &[]
    };
    assert!(
        Command::new(env::var_os("CC").unwrap_or_else(|| "cc".into()))
            .args(architecture_flags)
            .args(
                flags
                    .split_whitespace()
                    .filter(|arg| !arg.starts_with("-l") && !arg.starts_with("-L"))
            )
            .args(["-O2", "-c", source, "-o"])
            .arg(&object)
            .status()
            .expect("interactive builds require a C compiler")
            .success()
    );
    assert!(
        Command::new(env::var_os("AR").unwrap_or_else(|| "ar".into()))
            .arg("crs")
            .arg(&archive)
            .arg(&object)
            .status()
            .expect("interactive builds require ar")
            .success()
    );
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=recoil_{name}");
    for flag in flags.split_whitespace() {
        if let Some(path) = flag.strip_prefix("-L") {
            println!("cargo:rustc-link-search=native={path}");
        } else if let Some(lib) = flag.strip_prefix("-l") {
            println!("cargo:rustc-link-lib={lib}");
        }
    }
}
