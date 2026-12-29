//! The browser extension Tsundoku ships (`tsundoku/browser-extension`), built into the app: at each start the app packs
//! it as an `.xpi` (a plain zip) into the data folder's `browser-extension`, for Settings → Browser to show, with the
//! helper's name of this copy in it, so the extension always asks the copy that packed it.

use std::fs;
use std::io::{self, Cursor, Write};
use std::path::{Path, PathBuf};

use serde_json::Value;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

/// The extension's files, as the browser reads them.
const FILES: [(&str, &str); 23] = [
    (
        "manifest.json",
        include_str!("../../../browser-extension/manifest.json"),
    ),
    (
        "background.js",
        include_str!("../../../browser-extension/background.js"),
    ),
    (
        "confirmations.js",
        include_str!("../../../browser-extension/confirmations.js"),
    ),
    (
        "downloads.js",
        include_str!("../../../browser-extension/downloads.js"),
    ),
    (
        "handover.js",
        include_str!("../../../browser-extension/handover.js"),
    ),
    (
        "imageScan.js",
        include_str!("../../../browser-extension/imageScan.js"),
    ),
    (
        "images.js",
        include_str!("../../../browser-extension/images.js"),
    ),
    (
        "mediaProbe.js",
        include_str!("../../../browser-extension/mediaProbe.js"),
    ),
    (
        "options.html",
        include_str!("../../../browser-extension/options.html"),
    ),
    (
        "options.js",
        include_str!("../../../browser-extension/options.js"),
    ),
    (
        "page.js",
        include_str!("../../../browser-extension/page.js"),
    ),
    (
        "pageScan.js",
        include_str!("../../../browser-extension/pageScan.js"),
    ),
    (
        "popup.html",
        include_str!("../../../browser-extension/popup.html"),
    ),
    (
        "popup.js",
        include_str!("../../../browser-extension/popup.js"),
    ),
    (
        "restyle.js",
        include_str!("../../../browser-extension/restyle.js"),
    ),
    (
        "restyleOverlay.js",
        include_str!("../../../browser-extension/restyleOverlay.js"),
    ),
    (
        "streams.js",
        include_str!("../../../browser-extension/streams.js"),
    ),
    (
        "theme.js",
        include_str!("../../../browser-extension/theme.js"),
    ),
    (
        "tokens.css",
        include_str!("../../../browser-extension/tokens.css"),
    ),
    (
        "twoPhase.js",
        include_str!("../../../browser-extension/twoPhase.js"),
    ),
    (
        "videoButton.js",
        include_str!("../../../browser-extension/videoButton.js"),
    ),
    (
        "videoOverlay.js",
        include_str!("../../../browser-extension/videoOverlay.js"),
    ),
    (
        "icon.svg",
        include_str!("../../../browser-extension/icon.svg"),
    ),
];
/// The line naming the helper in `handover.js`, as written for the person's copy.
const HOST_LINE: &str = "export const HOST = 'io.github.fuzen777.tsundoku'";
/// The packed files' names start with this, then the version.
const FILE_PREFIX: &str = "Tsundoku Extension ";
const DEV_FILE_PREFIX: &str = "Tsundoku Dev Extension ";

/// The manifest of Tsundoku Dev's extension: another ID and name, so it stands beside the daily one in the browser.
fn dev_manifest(text: &str) -> io::Result<String> {
    let mut manifest: Value = serde_json::from_str(text)?;
    manifest["name"] = "Tsundoku Dev".into();
    manifest["action"]["default_title"] = "Tsundoku Dev".into();
    manifest["browser_specific_settings"]["gecko"]["id"] = super::DEV_EXTENSION_ID.into();
    serde_json::to_string_pretty(&manifest).map_err(io::Error::other)
}

/// The extension's version, from its manifest.
pub fn version() -> String {
    serde_json::from_str::<Value>(FILES[0].1)
        .ok()
        .and_then(|manifest| manifest.get("version")?.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// The extension packed for the helper named `host`. The same files always give the same bytes.
pub fn pack(host: &str) -> io::Result<Vec<u8>> {
    if !FILES.iter().any(|(_, text)| text.contains(HOST_LINE)) {
        return Err(io::Error::other("handover.js doesn't name the helper"));
    }
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(DateTime::default());
    for (name, text) in FILES {
        let text = if name == "handover.js" {
            text.replace(HOST_LINE, &format!("export const HOST = '{host}'"))
        } else if name == "manifest.json" && super::is_dev_host(host) {
            dev_manifest(text)?
        } else if name == "icon.svg" && super::is_dev_host(host) {
            include_str!("../../../src-tauri/icons/dev/icon-dev.svg").to_owned()
        } else {
            text.to_owned()
        };
        zip.start_file(name, options).map_err(io::Error::other)?;
        zip.write_all(text.as_bytes())?;
    }
    Ok(zip.finish().map_err(io::Error::other)?.into_inner())
}

/// Packs the extension into `folder` as "Tsundoku Extension <version>.xpi", unless it's there already, and deletes
/// other versions' files. Answers its path.
pub fn write(folder: &Path, host: &str) -> io::Result<PathBuf> {
    let packed = pack(host)?;
    fs::create_dir_all(folder)?;
    let prefix = if super::is_dev_host(host) {
        DEV_FILE_PREFIX
    } else {
        FILE_PREFIX
    };
    let name = format!("{prefix}{}.xpi", version());
    let file = folder.join(&name);
    if fs::read(&file).ok().as_deref() != Some(packed.as_slice()) {
        crate::atomic_file::write_atomically(&file, &packed)?;
    }
    for entry in fs::read_dir(folder)?.flatten() {
        let other = entry.file_name().to_string_lossy().into_owned();
        if other != name && other.starts_with(prefix) && other.ends_with(".xpi") {
            let _ = fs::remove_file(entry.path());
        }
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;

    fn read_back(packed: &[u8], name: &str) -> String {
        let mut archive = zip::ZipArchive::new(Cursor::new(packed)).unwrap();
        let mut text = String::new();
        archive
            .by_name(name)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        text
    }

    #[test]
    fn dev_packs_an_extension_of_its_own() {
        let host = "io.github.fuzen777.tsundoku.dev";
        let packed = pack(host).unwrap();
        let manifest: Value = serde_json::from_str(&read_back(&packed, "manifest.json")).unwrap();
        assert_eq!(manifest["name"], "Tsundoku Dev");
        assert_eq!(
            manifest["browser_specific_settings"]["gecko"]["id"],
            super::super::extension_id(host)
        );
        assert_ne!(super::super::extension_id(host), super::super::EXTENSION_ID);
        assert!(read_back(&packed, "handover.js").contains(&format!("HOST = '{host}'")));
    }

    #[test]
    fn packs_the_extension_for_its_own_helper() {
        let manifest: Value = serde_json::from_str(FILES[0].1).unwrap();
        assert_eq!(
            manifest["browser_specific_settings"]["gecko"]["id"],
            super::super::EXTENSION_ID
        );
        assert!(!version().is_empty());

        let packed = pack("io.github.fuzen777.tsundoku").unwrap();
        assert_eq!(
            pack("io.github.fuzen777.tsundoku").unwrap(),
            packed,
            "the same bytes"
        );
        let archive = zip::ZipArchive::new(Cursor::new(&packed)).unwrap();
        let mut names: Vec<String> = archive
            .file_names()
            .map(|name| name.unwrap().into_owned())
            .collect();
        names.sort_unstable();
        assert_eq!(version(), "0.5.17");
        assert_eq!(
            names,
            [
                "background.js",
                "confirmations.js",
                "downloads.js",
                "handover.js",
                "icon.svg",
                "imageScan.js",
                "images.js",
                "manifest.json",
                "mediaProbe.js",
                "options.html",
                "options.js",
                "page.js",
                "pageScan.js",
                "popup.html",
                "popup.js",
                "restyle.js",
                "restyleOverlay.js",
                "streams.js",
                "theme.js",
                "tokens.css",
                "twoPhase.js",
                "videoButton.js",
                "videoOverlay.js"
            ]
        );
        assert!(read_back(&packed, "handover.js").contains(HOST_LINE));
        for script in [
            "downloads.js",
            "imageScan.js",
            "images.js",
            "mediaProbe.js",
            "page.js",
            "pageScan.js",
            "popup.js",
            "options.js",
            "restyle.js",
            "restyleOverlay.js",
            "streams.js",
            "theme.js",
            "twoPhase.js",
            "videoButton.js",
            "videoOverlay.js",
        ] {
            assert!(
                !read_back(&packed, script).contains("innerHTML"),
                "{script}"
            );
        }

        let tokens_css = read_back(&packed, "tokens.css");
        for required in [
            "--color-bg",
            "--color-surface",
            "--color-card",
            "--color-input",
            "--color-line",
            "--color-line-strong",
            "--color-fg",
            "--color-accent",
            "--color-success",
            "--color-warning",
            "--color-danger",
            r#":root[data-theme="light"]"#,
            r#":root[data-theme="dark"]"#,
            r#":root[data-accent="indigo"]"#,
            r#":root[data-accent="teal"]"#,
            r#":root[data-accent="green"]"#,
            r#":root[data-accent="amber"]"#,
            r#":root[data-accent="rose"]"#,
            r#":root[data-accent="purple"]"#,
            r#":root[data-accent="custom"]"#,
            "prefers-reduced-motion: reduce",
        ] {
            assert!(tokens_css.contains(required), "missing token {required}");
        }

        let test_copy = pack("io.github.fuzen777.tsundoku.browsertest").unwrap();
        let handover = read_back(&test_copy, "handover.js");
        assert!(handover.contains("export const HOST = 'io.github.fuzen777.tsundoku.browsertest'"));
        assert!(!handover.contains(HOST_LINE));
    }

    #[test]
    fn keeps_one_file_and_only_this_versions() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("Tsundoku Extension 0.0.1.xpi"), b"old").unwrap();
        fs::write(
            folder.path().join("io.github.fuzen777.tsundoku.json"),
            b"{}",
        )
        .unwrap();
        let file = write(folder.path(), "io.github.fuzen777.tsundoku").unwrap();
        assert_eq!(
            file.file_name().unwrap().to_string_lossy(),
            format!("Tsundoku Extension {}.xpi", version())
        );
        let mut left: Vec<String> = fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort_unstable();
        assert_eq!(
            left,
            [
                format!("Tsundoku Extension {}.xpi", version()),
                "io.github.fuzen777.tsundoku.json".to_owned()
            ]
        );
        assert_eq!(
            write(folder.path(), "io.github.fuzen777.tsundoku").unwrap(),
            file
        );
    }
}
