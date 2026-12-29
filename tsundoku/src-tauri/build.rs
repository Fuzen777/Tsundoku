use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

/// Builds the bandwidth service's own small program (bandwidth/), which the app carries and installs when asked. In a
/// build folder of its own, since Cargo holds this one's lock.
fn build_bandwidth_service() {
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
    let carried = out.join("tsundoku-bandwidth-service.exe");
    println!("cargo::rerun-if-changed=../bandwidth");
    if env::var("CARGO_CFG_WINDOWS").is_err() {
        fs::write(&carried, []).expect("the build folder is writable");
        return;
    }
    let target = env::var("TARGET").expect("Cargo sets TARGET");
    let folder = out.join("bandwidth");
    let mut build = Command::new(env::var_os("CARGO").expect("Cargo sets CARGO"));
    build.args(["build", "--release", "--locked", "--target", &target]);
    // Publish-Portable.ps1 builds against the local Fuzen-Kit, which the lock file then names: this build has to as well.
    println!("cargo::rerun-if-env-changed=FUZEN_KIT_PATCH");
    if let Some(patch) = env::var_os("FUZEN_KIT_PATCH").filter(|patch| !patch.is_empty()) {
        build.arg("--config").arg(patch);
    }
    let status = build
        .arg("--manifest-path")
        .arg(Path::new("../bandwidth/Cargo.toml"))
        .arg("--target-dir")
        .arg(&folder)
        // Clippy's, when it's what runs this.
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("CLIPPY_ARGS")
        .status()
        .expect("Cargo starts");
    assert!(status.success(), "the bandwidth service didn't build");
    fs::copy(
        folder
            .join(&target)
            .join("release/tsundoku-bandwidth-service.exe"),
        &carried,
    )
    .expect("the bandwidth service was built");
}

fn main() {
    build_bandwidth_service();
    // tauri-build does not emit rerun-if-changed for icons, so watch them explicitly to keep the
    // embedded Windows resource icon and runtime window icon fresh after icon regeneration.
    for icon in [
        "icons/icon.ico",
        "icons/dev/icon.ico",
        "icons/dev/32x32.png",
        "icons/icon.png",
        "icons/32x32.png",
        "icons/128x128.png",
        "icons/128x128@2x.png",
    ] {
        println!("cargo::rerun-if-changed={icon}");
    }
    println!("cargo::rerun-if-changed=windows/app.manifest");
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(
        tauri_build::WindowsAttributes::new().app_manifest(include_str!("windows/app.manifest")),
    ))
    .expect("failed to run tauri-build");
}
