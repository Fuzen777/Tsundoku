//! The helper's registration, which Firefox-based browsers (Zen among them) read to start it: a manifest in the data
//! folder naming this exe, and `HKEY_CURRENT_USER\Software\Mozilla\NativeMessagingHosts\<name>` naming the manifest.
//! Written at each start, so it follows the copy that ran last, installed or portable. The helper's name comes from
//! the app's identifier, so a test copy with its own never takes over the registration of the person's copy.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::atomic_file::write_atomically;
use crate::torrents::handlers::Associations;

/// The extension's ID, the only one the browser lets start the helper.
pub const EXTENSION_ID: &str = "tsundoku@fuzen777";
/// Tsundoku Dev's, so both extensions can be in one browser.
pub const DEV_EXTENSION_ID: &str = "tsundoku-dev@fuzen777";
/// Where Firefox-based browsers look for helpers, under `HKEY_CURRENT_USER`.
const HOSTS_KEY: &str = r"Software\Mozilla\NativeMessagingHosts";

/// Whether a helper's name is Tsundoku Dev's.
pub fn is_dev_host(host: &str) -> bool {
    host.ends_with(".dev")
}

/// The ID of the extension that may start the helper named `host`.
pub fn extension_id(host: &str) -> &'static str {
    if is_dev_host(host) {
        DEV_EXTENSION_ID
    } else {
        EXTENSION_ID
    }
}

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
    /// No registry entry or manifest file for this copy.
    Missing,
    /// Another copy of Tsundoku holds the helper registration (`path` names its manifest or executable).
    OtherCopy { path: String },
    /// Writing or checking it failed, with Windows' reason.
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

#[derive(Deserialize)]
struct StoredManifest {
    name: Option<String>,
    path: Option<String>,
    #[serde(default)]
    allowed_extensions: Vec<String>,
}

/// Checks whether Firefox/Zen is currently registered to start *this* executable as the native host.
pub fn inspect(
    registry: &dyn Associations,
    folder: &Path,
    identifier: &str,
    exe: &Path,
) -> HelperRegistration {
    if !cfg!(windows) {
        return HelperRegistration::Unsupported;
    }
    let host = host_name(identifier);
    let expected_manifest = folder.join(format!("{host}.json"));
    let key = format!(r"{HOSTS_KEY}\{host}");
    let Some(registered_manifest) = registry
        .get(&key, "")
        .filter(|value| !value.trim().is_empty())
    else {
        return HelperRegistration::Missing;
    };
    if !same_path_str(&registered_manifest, &expected_manifest.to_string_lossy()) {
        return HelperRegistration::OtherCopy {
            path: registered_manifest,
        };
    }
    let raw = match fs::read(&expected_manifest) {
        Ok(raw) => raw,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return HelperRegistration::Missing;
        }
        Err(error) => {
            return HelperRegistration::Failed {
                error: error.to_string(),
            };
        }
    };
    let Ok(manifest) = serde_json::from_slice::<StoredManifest>(&raw) else {
        return HelperRegistration::Missing;
    };
    if manifest.name.as_deref() != Some(host.as_str())
        || !manifest
            .allowed_extensions
            .iter()
            .any(|allowed| allowed == extension_id(&host))
    {
        return HelperRegistration::Missing;
    }
    let Some(registered_exe) = manifest.path.filter(|path| !path.trim().is_empty()) else {
        return HelperRegistration::Missing;
    };
    if !same_path_str(&registered_exe, &exe.to_string_lossy()) {
        return HelperRegistration::OtherCopy {
            path: registered_exe,
        };
    }
    HelperRegistration::Registered
}

fn same_path_str(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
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
        allowed_extensions: [extension_id(&host)],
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

    #[test]
    fn inspects_missing_registered_and_other_copy_states() {
        let folder = tempfile::tempdir().unwrap();
        let registry = FakeAssociations::default();
        let id = "io.github.fuzen777.tsundoku";
        let exe_a = Path::new(r"D:\Apps\Tsundoku\tsundoku.exe");
        let exe_b = Path::new(r"E:\Portable\Tsundoku\tsundoku.exe");

        assert_eq!(
            inspect(&registry, folder.path(), id, exe_a),
            HelperRegistration::Missing
        );

        let manifest = register(&registry, folder.path(), id, exe_a).unwrap();
        assert_eq!(
            inspect(&registry, folder.path(), id, exe_a),
            HelperRegistration::Registered
        );
        // Manifest exe points at exe_a, while we inspect as exe_b -> OtherCopy naming exe_a.
        assert_eq!(
            inspect(&registry, folder.path(), id, exe_b),
            HelperRegistration::OtherCopy {
                path: exe_a.display().to_string(),
            }
        );

        // Registry points at another folder's manifest -> OtherCopy naming that manifest path.
        let key = format!(r"{HOSTS_KEY}\{}", host_name(id));
        registry
            .set(&key, "", r"Z:\Other\io.github.fuzen777.tsundoku.json")
            .unwrap();
        assert_eq!(
            inspect(&registry, folder.path(), id, exe_a),
            HelperRegistration::OtherCopy {
                path: r"Z:\Other\io.github.fuzen777.tsundoku.json".to_owned(),
            }
        );

        // Corrupt or removed manifest recovers to Missing (and Failed if unreadable directory).
        registry.set(&key, "", &manifest.to_string_lossy()).unwrap();
        fs::remove_file(&manifest).unwrap();
        assert_eq!(
            inspect(&registry, folder.path(), id, exe_a),
            HelperRegistration::Missing
        );
    }
}
