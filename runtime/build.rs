use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=src/window.c");
    if env::var_os("CARGO_FEATURE_INTERACTIVE").is_none() {
        return;
    }
    let config = Command::new("pkg-config")
        .args(["--cflags", "--libs", "sdl2"])
        .output()
        .expect("interactive builds require pkg-config and SDL2 development files");
    assert!(
        config.status.success(),
        "SDL2 development files not found: {}",
        String::from_utf8_lossy(&config.stderr)
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let object = out.join("window.o");
    let archive = out.join("librecoil_window.a");
    let flags = String::from_utf8(config.stdout).unwrap();
    assert!(
        Command::new(env::var_os("CC").unwrap_or_else(|| "cc".into()))
            .args(
                flags
                    .split_whitespace()
                    .filter(|arg| !arg.starts_with("-l") && !arg.starts_with("-L"))
            )
            .args(["-O2", "-c", "src/window.c", "-o"])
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
    println!("cargo:rustc-link-lib=static=recoil_window");
    for flag in flags.split_whitespace() {
        if let Some(path) = flag.strip_prefix("-L") {
            println!("cargo:rustc-link-search=native={path}");
        } else if let Some(lib) = flag.strip_prefix("-l") {
            println!("cargo:rustc-link-lib={lib}");
        }
    }
}
