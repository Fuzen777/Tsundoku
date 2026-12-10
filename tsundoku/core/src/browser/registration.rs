//! The helper's registration, which Firefox-based browsers (Zen among them) read to start it: a manifest in the data
//! folder naming this exe, and `HKEY_CURRENT_USER\Software\Mozilla\NativeMessagingHosts\<name>` naming the manifest.
//! Written at each start, so it follows the copy that ran last, installed or portable. The helper's name comes from
//! the app's identifier, so a test copy with its own never takes over the registration of the person's copy.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use ts_rs::TS;

use crate::atomic_file::write_atomically;
use crate::torrents::handlers::Associations;

/// The extension's ID, the only one the browser lets start the helper.
pub const EXTENSION_ID: &str = "tsundoku@fuzen777";
/// Where Firefox-based browsers look for helpers, under `HKEY_CURRENT_USER`.
const HOSTS_KEY: &str = r"Software\Mozilla\NativeMessagingHosts";

/// The helper's name for an app identifier: Firefox takes lowercase letters, digits, underscores and dots, a dot never
/// first, last or doubled. "io.github.fuzen777.tsundoku" stays as it is.
pub fn host_name(identifier: &str) -> String {
    let cleaned: String = identifier
        .chars()
        .map(|letter| {
            if letter.is_ascii_alphanumeric() || letter == '.' || letter == '_' {
                letter.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    cleaned
        .split('.')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(".")
}

/// Where the helper's registration stands, for Settings → Browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum HelperRegistration {
    /// The browser can start this copy as the helper.
    Registered,
    /// Writing it failed, with Windows' reason.
    Failed { error: String },
    /// Not on Windows.
    Unsupported,
}

#[derive(Serialize)]
struct Manifest<'a> {
    name: &'a str,
    description: &'a str,
    path: &'a str,
    #[serde(rename = "type")]
    kind: &'a str,
    allowed_extensions: [&'a str; 1],
}

/// Writes the manifest into `folder` naming `exe`, then the registry's entry naming the manifest (only when it names
/// another). Answers the manifest's path.
pub fn register(
    registry: &dyn Associations,
    folder: &Path,
    identifier: &str,
    exe: &Path,
) -> io::Result<PathBuf> {
    let host = host_name(identifier);
    fs::create_dir_all(folder)?;
    let manifest = folder.join(format!("{host}.json"));
    let exe = exe.to_string_lossy();
    let written = serde_json::to_vec_pretty(&Manifest {
        name: &host,
        description: "Tsundoku: passes the browser's downloads on to the running app",
        path: &exe,
        kind: "stdio",
        allowed_extensions: [EXTENSION_ID],
    })
    .map_err(io::Error::other)?;
    if fs::read(&manifest).ok().as_deref() != Some(written.as_slice()) {
        write_atomically(&manifest, &written)?;
    }
    let key = format!(r"{HOSTS_KEY}\{host}");
    let named = manifest.to_string_lossy();
    if registry.get(&key, "").as_deref() != Some(named.as_ref()) {
        registry.set(&key, "", &named)?;
    }
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::torrents::handlers::fake::FakeAssociations;

    #[test]
    fn names_the_helper_after_the_identifier() {
        assert_eq!(
            host_name("io.github.fuzen777.tsundoku"),
            "io.github.fuzen777.tsundoku"
        );
        assert_eq!(
            host_name("io.github.Fuzen777.tsundoku-browser-test"),
            "io.github.fuzen777.tsundoku_browser_test"
        );
        assert_eq!(host_name(".a..b."), "a.b");
    }

    #[test]
    fn registers_this_exe_and_follows_it_when_it_moves() {
        let folder = tempfile::tempdir().unwrap();
        let registry = FakeAssociations::default();
        let manifest = register(
            &registry,
            folder.path(),
            "io.github.fuzen777.tsundoku",
            Path::new(r"D:\Apps\Tsundoku\tsundoku.exe"),
        )
        .unwrap();
        assert_eq!(
            manifest,
            folder.path().join("io.github.fuzen777.tsundoku.json")
        );
        let written: serde_json::Value =
            serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
        assert_eq!(written["name"], "io.github.fuzen777.tsundoku");
        assert_eq!(written["path"], r"D:\Apps\Tsundoku\tsundoku.exe");
        assert_eq!(written["type"], "stdio");
        assert_eq!(written["allowed_extensions"][0], EXTENSION_ID);
        assert_eq!(
            registry.values(),
            [format!(
                r"software\mozilla\nativemessaginghosts\io.github.fuzen777.tsundoku | (Default) = {}",
                manifest.display()
            )]
        );

        // Another copy started: the manifest names it.
        register(
            &registry,
            folder.path(),
            "io.github.fuzen777.tsundoku",
            Path::new(r"C:\Users\me\AppData\Local\Tsundoku\tsundoku.exe"),
        )
        .unwrap();
        let written: serde_json::Value =
            serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
        assert_eq!(
            written["path"],
            r"C:\Users\me\AppData\Local\Tsundoku\tsundoku.exe"
        );

        // A test copy's own identifier never touches the person's entry.
        register(
            &registry,
            folder.path(),
            "io.github.fuzen777.tsundoku.browsertest",
            Path::new(r"D:\Dev\test\tsundoku.exe"),
        )
        .unwrap();
        assert_eq!(registry.values().len(), 2);
        assert!(registry.values()[0].contains(r"\io.github.fuzen777.tsundoku |"));
    }
}
