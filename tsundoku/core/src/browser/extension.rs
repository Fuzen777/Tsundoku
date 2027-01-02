//! The browser extension Tsundoku ships (`tsundoku/browser-extension`), built into the app: at each start the app writes
//! it into the data folder's `browser-extension`, for Settings → Browser to show, with the helper's name of this copy in
//! it, so the extension always asks the copy that wrote it. Firefox-based browsers get it as an `.xpi` (a plain zip),
//! Chromium-based ones as a folder they load as it is (`write_unpacked`), from the same files: what Chromium does another
//! way is in `chromium.js`, and its manifest is made from Firefox's.

use std::fs;
use std::io::{self, Cursor, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

/// The extension's files, as the browser reads them.
const FILES: [(&str, &str); 26] = [
    (
        "manifest.json",
        include_str!("../../../browser-extension/manifest.json"),
    ),
    (
        "background.js",
        include_str!("../../../browser-extension/background.js"),
    ),
    (
        "chromium.js",
        include_str!("../../../browser-extension/chromium.js"),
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
        "filePages.js",
        include_str!("../../../browser-extension/filePages.js"),
    ),
    (
        "handover.js",
        include_str!("../../../browser-extension/handover.js"),
    ),
    (
        "hostPages.js",
        include_str!("../../../browser-extension/hostPages.js"),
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
/// The icons Chromium-based browsers show, which don't take an SVG: the app's, by their size.
const CHROMIUM_ICONS: [(&str, &str, &[u8]); 2] = [
    (
        "32",
        "icon-32.png",
        include_bytes!("../../../src-tauri/icons/32x32.png"),
    ),
    (
        "128",
        "icon-128.png",
        include_bytes!("../../../src-tauri/icons/128x128.png"),
    ),
];
const DEV_CHROMIUM_ICONS: [(&str, &str, &[u8]); 2] = [
    (
        "32",
        "icon-32.png",
        include_bytes!("../../../src-tauri/icons/dev/32x32.png"),
    ),
    (
        "128",
        "icon-128.png",
        include_bytes!("../../../src-tauri/icons/dev/128x128.png"),
    ),
];
/// The public keys the extension's IDs in Chromium-based browsers come from (`registration`), so each stays the same
/// wherever its folder is. Nothing is signed with them.
const CHROMIUM_KEY: &str = "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEA5NXjRi513eYqyNsId6MLiFBszu7x0SYSxFWLwAl/GxzzWjP9wNdZKcXTeJ1DD74hEm3ld3FCAPciyGAs0Pl75UTFjBlz0AXX2TJr2b8W5QRQfRp4cEW+opjjAl3ttkOSxNzMOdJrONrdyoi8FxOU7NtUO87wT/fg72ogRQu80y+U6xrxHzpsDAlfeQ74l4u24tvsddrk4egaudTjuxasYajJ3wqQsNSWIXPP563hc6wg6Pg8iPq3Kq4mG1RNMQAN+zqJ0kuBjNejhGx8J4Bb9QyZ11P3Plq/CFQ18jFZ5Bz7g87C1UisQn1NRPidH+bjJnuuezOrxLJnqokuP7w2WQIDAQAB";
const DEV_CHROMIUM_KEY: &str = "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEA26Sucd6UzbZP05xb3ks42T2ZgB/Pjdq2ULBrGIVLkZt1s0unE9BQ1yfRypGMZ0dCuE8rJAhBDpSqCpy6F7X/3krhjW0sv+9yj4avBcnsWEglTzWYfswokc0fz3s0uk6jqcvKD1jQI9XXzQO5YdfBv4ZcBmWh9xrepL74m7PzL5iOPuHrErfqthUde2ORWG4gYW8AbTcbguSlyCYCX+injL8U3Lg1mFr6HI1F6sUdwCDdDiAInMDIvf7wjUCuFkJxap7B8VShW6z+pyb6+UxSJRGWoY6hbvlF24G1P9CKg18S0c83Njkj3Dsd+WPIBqnYacufYYZohAZfqCi6tJHUnwIDAQAB";
/// The folder Chromium-based browsers load, beside the packed file.
const CHROMIUM_FOLDER: &str = "Chromium";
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

/// The manifest for Chromium-based browsers, from Firefox's (`text`, already Tsundoku Dev's or not): its own ID, icons
/// and background, `chromium.js` ahead of the page's scripts, and what only one of the two knows left out or added.
fn chromium_manifest(text: &str, host: &str) -> io::Result<String> {
    let mut manifest: Value = serde_json::from_str(text)?;
    let missing = || io::Error::other("the manifest isn't as expected");
    let fields = manifest.as_object_mut().ok_or_else(missing)?;
    let (key, icons) = if super::is_dev_host(host) {
        (DEV_CHROMIUM_KEY, DEV_CHROMIUM_ICONS)
    } else {
        (CHROMIUM_KEY, CHROMIUM_ICONS)
    };
    let icons: Value = icons
        .iter()
        .map(|(size, file, _)| ((*size).to_owned(), Value::from(*file)))
        .collect::<serde_json::Map<_, _>>()
        .into();
    fields.remove("browser_specific_settings");
    fields.insert("key".to_owned(), key.into());
    fields.insert("minimum_chrome_version".to_owned(), "120".into());
    fields.insert(
        "background".to_owned(),
        json!({ "service_worker": "background.js", "type": "module" }),
    );
    fields.insert("icons".to_owned(), icons.clone());
    fields
        .get_mut("action")
        .and_then(Value::as_object_mut)
        .ok_or_else(missing)?
        .insert("default_icon".to_owned(), icons);
    let permissions = fields
        .get_mut("permissions")
        .and_then(Value::as_array_mut)
        .ok_or_else(missing)?;
    permissions.retain(|permission| permission != "webRequestBlocking");
    permissions.extend(["alarms".into(), "scripting".into()]);
    for scripts in fields
        .get_mut("content_scripts")
        .and_then(Value::as_array_mut)
        .ok_or_else(missing)?
    {
        // The page's own world has no extension functions to adapt.
        if scripts.get("world").is_none() {
            scripts["js"]
                .as_array_mut()
                .ok_or_else(missing)?
                .insert(0, "chromium.js".into());
        }
    }
    serde_json::to_string_pretty(&manifest).map_err(io::Error::other)
}

/// The extension's version, from its manifest.
pub fn version() -> String {
    serde_json::from_str::<Value>(FILES[0].1)
        .ok()
        .and_then(|manifest| manifest.get("version")?.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// The extension's files for the helper named `host`, by name.
fn files(host: &str) -> io::Result<Vec<(&'static str, String)>> {
    if !FILES.iter().any(|(_, text)| text.contains(HOST_LINE)) {
        return Err(io::Error::other("handover.js doesn't name the helper"));
    }
    FILES
        .iter()
        .map(|&(name, text)| {
            let text = if name == "handover.js" {
                text.replace(HOST_LINE, &format!("export const HOST = '{host}'"))
            } else if name == "manifest.json" && super::is_dev_host(host) {
                dev_manifest(text)?
            } else if name == "icon.svg" && super::is_dev_host(host) {
                include_str!("../../../src-tauri/icons/dev/icon-dev.svg").to_owned()
            } else {
                text.to_owned()
            };
            Ok((name, text))
        })
        .collect()
}

/// The extension packed for the helper named `host`. The same files always give the same bytes.
pub fn pack(host: &str) -> io::Result<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(DateTime::default());
    for (name, text) in files(host)? {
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

/// Writes the extension into `folder`'s own folder for Chromium-based browsers, which load it from there and keep doing
/// so: only what changed is written, and files an earlier version had are deleted. Answers its path.
pub fn write_unpacked(folder: &Path, host: &str) -> io::Result<PathBuf> {
    let unpacked = folder.join(CHROMIUM_FOLDER);
    fs::create_dir_all(&unpacked)?;
    let icons = if super::is_dev_host(host) {
        DEV_CHROMIUM_ICONS
    } else {
        CHROMIUM_ICONS
    };
    let mut written: Vec<(&str, Vec<u8>)> = icons
        .iter()
        .map(|(_, file, bytes)| (*file, bytes.to_vec()))
        .collect();
    let mut manifest = None;
    for (name, text) in files(host)? {
        if name == "manifest.json" {
            manifest = Some(chromium_manifest(&text, host)?);
        } else {
            written.push((name, text.into_bytes()));
        }
    }
    // Last, since it carries the version: a browser that reads the folder meanwhile finds the files it names.
    if let Some(manifest) = manifest {
        written.push(("manifest.json", manifest.into_bytes()));
    }
    for (name, bytes) in &written {
        let file = unpacked.join(name);
        if fs::read(&file).ok().as_deref() != Some(bytes.as_slice()) {
            crate::atomic_file::write_atomically(&file, bytes)?;
        }
    }
    for entry in fs::read_dir(&unpacked)?.flatten() {
        let name = entry.file_name();
        if entry.path().is_file() && !written.iter().any(|(kept, _)| name == **kept) {
            let _ = fs::remove_file(entry.path());
        }
    }
    Ok(unpacked)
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
        assert_eq!(version(), "0.7.10");
        assert_eq!(
            names,
            [
                "background.js",
                "chromium.js",
                "confirmations.js",
                "downloads.js",
                "filePages.js",
                "handover.js",
                "hostPages.js",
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
    fn writes_a_folder_for_chromium_browsers_and_keeps_it_current() {
        let folder = tempfile::tempdir().unwrap();
        let read = |file: &Path| fs::read_to_string(file).unwrap();
        for (host, name, key) in [
            ("io.github.fuzen777.tsundoku", "Tsundoku", CHROMIUM_KEY),
            (
                "io.github.fuzen777.tsundoku.dev",
                "Tsundoku Dev",
                DEV_CHROMIUM_KEY,
            ),
        ] {
            let unpacked = write_unpacked(folder.path(), host).unwrap();
            assert_eq!(unpacked, folder.path().join("Chromium"));
            let manifest: Value =
                serde_json::from_str(&read(&unpacked.join("manifest.json"))).unwrap();
            assert_eq!(manifest["name"], name);
            assert_eq!(manifest["version"], version());
            assert_eq!(manifest["key"], key);
            assert_eq!(manifest["background"]["service_worker"], "background.js");
            assert_eq!(manifest["background"].get("scripts"), None);
            assert_eq!(manifest.get("browser_specific_settings"), None);
            let permissions = manifest["permissions"].as_array().unwrap();
            assert!(!permissions.contains(&"webRequestBlocking".into()));
            assert!(permissions.contains(&"nativeMessaging".into()));
            assert_eq!(manifest["content_scripts"][0]["js"][0], "mediaProbe.js");
            assert_eq!(manifest["content_scripts"][1]["js"][0], "chromium.js");
            for icons in [&manifest["icons"], &manifest["action"]["default_icon"]] {
                for file in icons.as_object().unwrap().values() {
                    assert!(unpacked.join(file.as_str().unwrap()).is_file(), "{file}");
                }
            }
            assert!(read(&unpacked.join("handover.js")).contains(&format!("HOST = '{host}'")));
        }

        // An earlier version's file goes, one that was changed is put back, and what a browser keeps there stays.
        let unpacked = folder.path().join("Chromium");
        fs::write(unpacked.join("gone.js"), b"old").unwrap();
        fs::write(unpacked.join("page.js"), b"old").unwrap();
        fs::create_dir(unpacked.join("_metadata")).unwrap();
        write_unpacked(folder.path(), "io.github.fuzen777.tsundoku").unwrap();
        assert!(!unpacked.join("gone.js").exists());
        assert_ne!(read(&unpacked.join("page.js")), "old");
        assert!(unpacked.join("_metadata").is_dir());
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
