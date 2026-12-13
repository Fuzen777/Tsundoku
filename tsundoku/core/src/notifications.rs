//! Windows notification identity (`AppUserModelId`) and icon registration, so both installed and portable copies
//! show Tsundoku's icon and name in toasts and Action Center instead of a broken image placeholder.

use std::fs;
use std::io;
use std::path::{Component, Path, Prefix};

use crate::atomic_file::write_atomically;
use crate::data_folder::DataPaths;
use crate::torrents::handlers::Associations;

const AUMID_KEY: &str = r"Software\Classes\AppUserModelId";
pub const DISPLAY_NAME: &str = "Tsundoku";
const ICON_BACKGROUND_COLOR: &str = "0";

/// Registry subkey under `HKEY_CURRENT_USER` for `identifier`'s notification identity.
pub fn aumid_key(identifier: &str) -> String {
    format!(r"{AUMID_KEY}\{identifier}")
}

/// Whether `exe` should register the Windows notification AUMID: skipped for Cargo `target\debug` and `target\release`
/// builds (matching `tauri-plugin-notification`), so dev runs never overwrite the real copy's registration.
pub fn should_register_aumid(exe: &Path) -> bool {
    let Some(dir) = exe.parent() else {
        return true;
    };
    let mut parts = dir.components().filter_map(|component| match component {
        Component::Normal(part) => Some(part),
        _ => None,
    });
    let Some(last) = parts.next_back().and_then(|part| part.to_str()) else {
        return true;
    };
    let Some(prev) = parts.next_back().and_then(|part| part.to_str()) else {
        return true;
    };
    !(prev.eq_ignore_ascii_case("target")
        && (last.eq_ignore_ascii_case("debug") || last.eq_ignore_ascii_case("release")))
}

/// Plain Windows path string without any `\\?\` or `\\?\UNC\` verbatim prefix.
pub fn clean_windows_path(path: &Path) -> String {
    let mut components = path.components();
    if let Some(Component::Prefix(prefix)) = components.next() {
        let root = match prefix.kind() {
            Prefix::VerbatimDisk(drive) => Some(format!(r"{}:\", char::from(drive))),
            Prefix::VerbatimUNC(server, share) => Some(format!(
                r"\\{}\{}\",
                server.to_string_lossy(),
                share.to_string_lossy()
            )),
            _ => None,
        };
        if let Some(root) = root {
            return Path::new(&root)
                .join(components.as_path())
                .to_string_lossy()
                .into_owned();
        }
    }
    path.to_string_lossy().into_owned()
}

/// Default installed release data folder's `notification-icon.png`, used by uninstall cleanup to check ownership.
pub fn installed_icon_file(identifier: &str) -> Option<std::path::PathBuf> {
    dirs::data_local_dir().map(|dir| DataPaths::new(dir.join(identifier)).notification_icon_file())
}

/// Writes `icon_png` atomically to `icon_file` and ensures `HKCU\Software\Classes\AppUserModelId\<identifier>` points
/// at it with Tsundoku's display name and transparent icon background.
pub fn register(
    registry: &dyn Associations,
    identifier: &str,
    icon_file: &Path,
    icon_png: &[u8],
) -> io::Result<std::path::PathBuf> {
    if let Some(parent) = icon_file.parent() {
        fs::create_dir_all(parent)?;
    }
    if fs::read(icon_file).ok().as_deref() != Some(icon_png) {
        write_atomically(icon_file, icon_png)?;
    }
    let key = aumid_key(identifier);
    let icon_uri = clean_windows_path(icon_file);
    for (name, value) in [
        ("DisplayName", DISPLAY_NAME),
        ("IconUri", icon_uri.as_str()),
        ("IconBackgroundColor", ICON_BACKGROUND_COLOR),
    ] {
        if registry.get(&key, name).as_deref() != Some(value) {
            registry.set(&key, name, value)?;
        }
    }
    Ok(icon_file.to_path_buf())
}

/// Removes the AUMID registry entry when `IconUri` matches `own_icon_file`, so uninstalling an installed copy leaves
/// a portable copy's registration untouched.
pub fn unregister(
    registry: &dyn Associations,
    identifier: &str,
    own_icon_file: &Path,
) -> io::Result<()> {
    let key = aumid_key(identifier);
    let Some(recorded) = registry.get(&key, "IconUri") else {
        return Ok(());
    };
    let expected = clean_windows_path(own_icon_file);
    if recorded.trim().eq_ignore_ascii_case(expected.trim()) {
        registry.remove_key(&key)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::torrents::handlers::fake::FakeAssociations;

    #[test]
    fn skips_cargo_target_builds_and_allows_installed_and_portable_copies() {
        assert!(!should_register_aumid(Path::new(
            r"D:\Dev\tsundoku\target\debug\Tsundoku.exe"
        )));
        assert!(!should_register_aumid(Path::new(
            r"C:\repo\target\release\tsundoku.exe"
        )));
        assert!(!should_register_aumid(Path::new(
            r"C:\repo\TARGET\Debug\tsundoku.exe"
        )));
        assert!(should_register_aumid(Path::new(
            r"C:\Users\Fuzen\AppData\Local\Tsundoku\Tsundoku.exe"
        )));
        assert!(should_register_aumid(Path::new(
            r"D:\Apps\Fuzen\Tsundoku\Tsundoku.exe"
        )));
        assert!(should_register_aumid(Path::new(
            r"C:\Users\Fuzen\AppData\Local\Temp\browsertest\Tsundoku.exe"
        )));
    }

    #[cfg(windows)]
    #[test]
    fn strips_verbatim_windows_prefixes() {
        assert_eq!(
            clean_windows_path(Path::new(
                r"\\?\D:\Apps\Tsundoku\data\notification-icon.png"
            )),
            r"D:\Apps\Tsundoku\data\notification-icon.png"
        );
        assert_eq!(
            clean_windows_path(Path::new(
                r"\\?\UNC\server\share\data\notification-icon.png"
            )),
            r"\\server\share\data\notification-icon.png"
        );
        assert_eq!(
            clean_windows_path(Path::new(r"C:\Users\Fuzen\icon.png")),
            r"C:\Users\Fuzen\icon.png"
        );
    }

    #[test]
    fn registers_icon_atomically_and_updates_when_changed_or_moved() {
        let dir = tempfile::tempdir().unwrap();
        let icon = dir.path().join("data").join("notification-icon.png");
        let registry = FakeAssociations::default();
        let id = "io.github.fuzen777.tsundoku";

        let written = register(&registry, id, &icon, b"png-v1").unwrap();
        assert_eq!(written, icon);
        assert_eq!(fs::read(&icon).unwrap(), b"png-v1");
        let key = aumid_key(id);
        assert_eq!(
            registry.get(&key, "DisplayName").as_deref(),
            Some("Tsundoku")
        );
        assert_eq!(
            registry.get(&key, "IconUri").as_deref(),
            Some(clean_windows_path(&icon).as_str())
        );
        assert_eq!(
            registry.get(&key, "IconBackgroundColor").as_deref(),
            Some("0")
        );

        // Idempotent when bytes and registry values already match.
        register(&registry, id, &icon, b"png-v1").unwrap();
        // Updates icon bytes when bundled icon changes.
        register(&registry, id, &icon, b"png-v2").unwrap();
        assert_eq!(fs::read(&icon).unwrap(), b"png-v2");

        // Another copy running from another folder updates IconUri.
        let portable_icon = dir.path().join("portable").join("notification-icon.png");
        register(&registry, id, &portable_icon, b"png-v2").unwrap();
        assert_eq!(
            registry.get(&key, "IconUri").as_deref(),
            Some(clean_windows_path(&portable_icon).as_str())
        );
    }

    #[test]
    fn unregister_only_removes_aumid_when_owned_by_that_copy() {
        let dir = tempfile::tempdir().unwrap();
        let installed_icon = dir.path().join("installed").join("notification-icon.png");
        let portable_icon = dir.path().join("portable").join("notification-icon.png");
        let registry = FakeAssociations::default();
        let id = "io.github.fuzen777.tsundoku";
        let key = aumid_key(id);

        // No-op when absent.
        unregister(&registry, id, &installed_icon).unwrap();
        assert!(!registry.key_exists(&key));

        // Registered by portable copy -> uninstalling installed copy keeps portable's key.
        register(&registry, id, &portable_icon, b"png").unwrap();
        unregister(&registry, id, &installed_icon).unwrap();
        assert!(registry.key_exists(&key));
        assert_eq!(
            registry.get(&key, "IconUri").as_deref(),
            Some(clean_windows_path(&portable_icon).as_str())
        );

        // Matching icon path -> removes key cleanly.
        unregister(&registry, id, &portable_icon).unwrap();
        assert!(!registry.key_exists(&key));
    }
}
