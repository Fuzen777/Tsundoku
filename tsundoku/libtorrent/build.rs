//! Builds the C++ side of the bridge (src/shim.cc) and links libtorrent: on Windows from the vcpkg tree VCPKG_ROOT
//! names, set up by Scripts\Setup-Libtorrent.ps1 (libtorrent[core] for the x64-windows-static-md triplet); elsewhere
//! through pkg-config.

#[cfg(windows)]
use std::path::{Path, PathBuf};

/// What a build without libtorrent says, as the one sentence it fails with.
#[cfg(windows)]
const NOT_SET_UP: &str = "libtorrent isn't set up for this build: run Scripts\\Setup-Libtorrent.ps1 from the project \
    root, then set VCPKG_ROOT as it says (on this PC, in .cargo\\config.toml).";

fn main() {
    println!("cargo:rerun-if-changed=src/lib.rs");
    println!("cargo:rerun-if-changed=src/shim.cc");
    println!("cargo:rerun-if-changed=src/shim.h");
    println!("cargo:rerun-if-env-changed=VCPKG_ROOT");

    let mut build = cxx_build::bridge("src/lib.rs");
    build.file("src/shim.cc").std("c++17");
    let link_lines = found_libtorrent(&mut build);
    build.compile("tsundoku_libtorrent_shim");
    // After the shim, so that a linker reading left to right still finds what the shim asks of libtorrent.
    for line in link_lines {
        println!("{line}");
    }
}

fn define_one(build: &mut cc::Build, define: &str) {
    match define.split_once('=') {
        Some((name, value)) => build.define(name, Some(value)),
        None => build.define(define, None),
    };
}

#[cfg(not(windows))]
fn found_libtorrent(build: &mut cc::Build) -> Vec<String> {
    let library = match pkg_config::Config::new()
        .cargo_metadata(false)
        .probe("libtorrent-rasterbar")
    {
        Ok(library) => library,
        Err(error) => {
            eprintln!("libtorrent-rasterbar 2.1 wasn't found through pkg-config: {error}");
            std::process::exit(1);
        }
    };
    for path in &library.include_paths {
        build.include(path);
    }
    for (name, value) in &library.defines {
        build.define(name, value.as_deref());
    }
    let mut lines = Vec::new();
    for path in &library.link_paths {
        lines.push(format!("cargo:rustc-link-search=native={}", path.display()));
    }
    for name in &library.libs {
        lines.push(format!("cargo:rustc-link-lib={name}"));
    }
    lines
}

#[cfg(windows)]
fn found_libtorrent(build: &mut cc::Build) -> Vec<String> {
    if std::env::var_os("VCPKG_ROOT").is_none() {
        eprintln!("{NOT_SET_UP}");
        std::process::exit(1);
    }
    let library = match vcpkg::Config::new()
        .cargo_metadata(false)
        .emit_includes(false)
        .find_package("libtorrent")
    {
        Ok(library) => library,
        Err(error) => {
            eprintln!("{NOT_SET_UP} ({error})");
            std::process::exit(1);
        }
    };
    for path in &library.include_paths {
        build.include(path);
    }
    // libtorrent's headers must see the settings the library was built with (TORRENT_USE_OPENSSL and the like).
    let defines = library
        .include_paths
        .first()
        .and_then(|include| include.parent().map(Path::to_path_buf))
        .map(|installed| exported_defines(&installed))
        .unwrap_or_default();
    if defines.is_empty() {
        eprintln!("libtorrent's exported defines weren't found in its CMake package: {NOT_SET_UP}");
        std::process::exit(1);
    }
    for define in &defines {
        define_one(build, define);
    }
    // Boost's headers would otherwise ask the linker for libraries by names vcpkg doesn't use.
    build.define("BOOST_ALL_NO_LIB", None);
    build.define("NOMINMAX", None);
    build.define("WIN32_LEAN_AND_MEAN", None);
    build.flag_if_supported("/EHsc");
    build.flag_if_supported("/bigobj");

    let mut lines = library.cargo_metadata.clone();
    // What libtorrent and OpenSSL take from Windows itself.
    for system in [
        "iphlpapi", "ws2_32", "wsock32", "mswsock", "dbghelp", "crypt32", "bcrypt", "advapi32",
        "user32",
    ] {
        lines.push(format!("cargo:rustc-link-lib={system}"));
    }
    lines
}

/// The compile definitions libtorrent's CMake package exports, read from the `*Targets.cmake` file under the vcpkg
/// triplet's `share` folder. Generator expressions are left out.
#[cfg(windows)]
fn exported_defines(installed: &Path) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let Ok(packages) = std::fs::read_dir(installed.join("share")) else {
        return found;
    };
    let folders: Vec<PathBuf> = packages
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.to_ascii_lowercase().contains("torrent"))
        })
        .collect();
    for folder in folders {
        let Ok(files) = std::fs::read_dir(&folder) else {
            continue;
        };
        for file in files.flatten().map(|entry| entry.path()) {
            let is_targets = file
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with("Targets.cmake"));
            let Some(text) = is_targets
                .then(|| std::fs::read_to_string(&file).ok())
                .flatten()
            else {
                continue;
            };
            for line in text.lines() {
                let Some((_, rest)) = line.split_once("INTERFACE_COMPILE_DEFINITIONS") else {
                    continue;
                };
                for define in rest.trim().trim_matches('"').split(';') {
                    let define = define.trim().trim_matches('"');
                    if !define.is_empty()
                        && !define.contains('$')
                        && !found.iter().any(|known| known == define)
                    {
                        found.push(define.to_owned());
                    }
                }
            }
        }
    }
    found
}
