//! The helper's registration, which browsers read to start it: a manifest in the data folder naming this exe, and a
//! registry entry naming the manifest. Firefox-based browsers (Zen among them) and Chromium-based ones (Dia, Chrome,
//! Edge…) each have their own of both (`Family`). Written at each start, so it follows the copy that ran last, installed or portable. The helper's name comes from
//! the app's identifier, so a test copy with its own never takes over the registration of the person's copy.

use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::atomic_file::write_atomically;
use fuzen_launch::Registry;

/// The extension's ID, the only one the browser lets start the helper.
pub const EXTENSION_ID: &str = "tsundoku@fuzen777";
/// Tsundoku Dev's, so both extensions can be in one browser.
pub const DEV_EXTENSION_ID: &str = "tsundoku-dev@fuzen777";
/// The ID Chromium gives the extension from the public key in its manifest (`CHROMIUM_KEY`), wherever its folder is.
const CHROMIUM_EXTENSION_ID: &str = "kkbhlfofkpfjocfcpmfbbogdpoealplg";
/// Tsundoku Dev's.
const DEV_CHROMIUM_EXTENSION_ID: &str = "lfkinibhmbmmpmjplfgopfdjnnhbakfk";

/// The browsers that find the helper the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    Firefox,
    Chromium,
}

impl Family {
    const ALL: [Self; 2] = [Self::Firefox, Self::Chromium];

    /// Where its browsers look for helpers, under `HKEY_CURRENT_USER`. Every Chromium-based browser reads Chrome's,
    /// besides its own if it has one.
    const fn hosts_key(self) -> &'static str {
        match self {
            Self::Firefox => r"Software\Mozilla\NativeMessagingHosts",
            Self::Chromium => r"Software\Google\Chrome\NativeMessagingHosts",
        }
    }

    fn key(self, host: &str) -> String {
        format!(r"{}\{host}", self.hosts_key())
    }

    /// Its manifest's file. Each family has one of its own, as neither knows the other's field for who may start it.
    fn manifest_file(self, host: &str) -> String {
        match self {
            Self::Firefox => format!("{host}.json"),
            Self::Chromium => format!("{host}.chromium.json"),
        }
    }

    /// The manifest for `exe`, with the only extension the browser lets start it.
    fn manifest<'a>(self, host: &'a str, exe: &'a str) -> Manifest<'a> {
        let (extensions, origins) = match self {
            Self::Firefox => (Some([extension_id(host)]), None),
            Self::Chromium => (None, Some([chromium_origin(host)])),
        };
        Manifest {
            name: host,
            description: "Tsundoku: passes the browser's downloads on to the running app",
            path: exe,
            kind: "stdio",
            allowed_extensions: extensions,
            allowed_origins: origins,
        }
    }

    /// Whether `manifest` lets this app's extension start the helper.
    fn allows(self, manifest: &StoredManifest, host: &str) -> bool {
        match self {
            Self::Firefox => manifest
                .allowed_extensions
                .iter()
                .any(|allowed| allowed == extension_id(host)),
            Self::Chromium => manifest.allowed_origins.contains(&chromium_origin(host)),
        }
    }
}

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

/// The address Chromium-based browsers know the extension that may start the helper named `host` by, which they pass to
/// the helper as they start it.
pub(super) fn chromium_origin(host: &str) -> String {
    let id = if is_dev_host(host) {
        DEV_CHROMIUM_EXTENSION_ID
    } else {
        CHROMIUM_EXTENSION_ID
    };
    format!("chrome-extension://{id}/")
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
    #[serde(skip_serializing_if = "Option::is_none")]
    allowed_extensions: Option<[&'a str; 1]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    allowed_origins: Option<[String; 1]>,
}

#[derive(Deserialize)]
struct StoredManifest {
    name: Option<String>,
    path: Option<String>,
    #[serde(default)]
    allowed_extensions: Vec<String>,
    #[serde(default)]
    allowed_origins: Vec<String>,
}

/// Checks whether browsers of both families are currently registered to start *this* executable as the native host:
/// answers the first that isn't.
pub fn inspect(
    registry: &dyn Registry,
    folder: &Path,
    identifier: &str,
    exe: &Path,
) -> HelperRegistration {
    if !cfg!(windows) {
        return HelperRegistration::Unsupported;
    }
    let host = host_name(identifier);
    Family::ALL
        .into_iter()
        .map(|family| inspect_family(family, registry, folder, &host, exe))
        .find(|registration| *registration != HelperRegistration::Registered)
        .unwrap_or(HelperRegistration::Registered)
}

fn inspect_family(
    family: Family,
    registry: &dyn Registry,
    folder: &Path,
    host: &str,
    exe: &Path,
) -> HelperRegistration {
    let expected_manifest = folder.join(family.manifest_file(host));
    let Some(registered_manifest) = registry
        .get(&family.key(host), "")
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
    if manifest.name.as_deref() != Some(host) || !family.allows(&manifest, host) {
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

/// Writes each family's manifest into `folder` naming `exe`, then the registry's entry naming the manifest (only when
/// it names another).
pub fn register(
    registry: &dyn Registry,
    folder: &Path,
    identifier: &str,
    exe: &Path,
) -> io::Result<()> {
    let host = host_name(identifier);
    let exe = exe.to_string_lossy();
    fs::create_dir_all(folder)?;
    for family in Family::ALL {
        let manifest = folder.join(family.manifest_file(&host));
        let written =
            serde_json::to_vec_pretty(&family.manifest(&host, &exe)).map_err(io::Error::other)?;
        if fs::read(&manifest).ok().as_deref() != Some(written.as_slice()) {
            write_atomically(&manifest, &written)?;
        }
        let key = family.key(&host);
        let named = manifest.to_string_lossy();
        if registry.get(&key, "").as_deref() != Some(named.as_ref()) {
            registry.set(&key, "", &named)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use fuzen_launch::FakeRegistry;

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
        let registry = FakeRegistry::default();
        let hosts_key = Family::Firefox.hosts_key();
        register(
            &registry,
            folder.path(),
            "io.github.fuzen777.tsundoku",
            Path::new(r"D:\Apps\Tsundoku\tsundoku.exe"),
        )
        .unwrap();
        let manifest = folder.path().join("io.github.fuzen777.tsundoku.json");
        let written: serde_json::Value =
            serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
        assert_eq!(written["name"], "io.github.fuzen777.tsundoku");
        assert_eq!(written["path"], r"D:\Apps\Tsundoku\tsundoku.exe");
        assert_eq!(written["type"], "stdio");
        assert_eq!(written["allowed_extensions"][0], EXTENSION_ID);
        assert_eq!(written.get("allowed_origins"), None);
        assert_eq!(
            registry.get(&format!(r"{hosts_key}\io.github.fuzen777.tsundoku"), ""),
            Some(manifest.display().to_string())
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
        assert_eq!(registry.subkeys(hosts_key).len(), 2);
        assert_eq!(
            registry.get(&format!(r"{hosts_key}\io.github.fuzen777.tsundoku"), ""),
            Some(manifest.display().to_string())
        );
    }

    #[test]
    fn registers_for_chromium_browsers_beside_firefox_ones() {
        let folder = tempfile::tempdir().unwrap();
        let registry = FakeRegistry::default();
        let exe = Path::new(r"D:\Apps\Tsundoku\tsundoku.exe");
        for (id, extension) in [
            ("io.github.fuzen777.tsundoku", CHROMIUM_EXTENSION_ID),
            ("io.github.fuzen777.tsundoku.dev", DEV_CHROMIUM_EXTENSION_ID),
        ] {
            register(&registry, folder.path(), id, exe).unwrap();
            let manifest = folder.path().join(format!("{id}.chromium.json"));
            let written: serde_json::Value =
                serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
            assert_eq!(written["name"], id);
            assert_eq!(written["path"], r"D:\Apps\Tsundoku\tsundoku.exe");
            assert_eq!(
                written["allowed_origins"][0],
                format!("chrome-extension://{extension}/")
            );
            assert_eq!(written.get("allowed_extensions"), None);
            let key = Family::Chromium.key(id);
            assert_eq!(registry.get(&key, ""), Some(manifest.display().to_string()));
            assert_eq!(
                inspect(&registry, folder.path(), id, exe),
                HelperRegistration::Registered
            );

            // Only the Chromium one is gone: said all the same, and put back by Repair Connection.
            fs::remove_file(&manifest).unwrap();
            assert_eq!(
                inspect(&registry, folder.path(), id, exe),
                HelperRegistration::Missing
            );
            register(&registry, folder.path(), id, exe).unwrap();
            assert_eq!(
                inspect(&registry, folder.path(), id, exe),
                HelperRegistration::Registered
            );
        }
    }

    #[test]
    fn inspects_missing_registered_and_other_copy_states() {
        let folder = tempfile::tempdir().unwrap();
        let registry = FakeRegistry::default();
        let id = "io.github.fuzen777.tsundoku";
        let exe_a = Path::new(r"D:\Apps\Tsundoku\tsundoku.exe");
        let exe_b = Path::new(r"E:\Portable\Tsundoku\tsundoku.exe");

        assert_eq!(
            inspect(&registry, folder.path(), id, exe_a),
            HelperRegistration::Missing
        );

        register(&registry, folder.path(), id, exe_a).unwrap();
        let manifest = folder.path().join(format!("{id}.json"));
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
        let key = Family::Firefox.key(&host_name(id));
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
