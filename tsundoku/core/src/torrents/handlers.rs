//! Opening magnet links and .torrent files with Tsundoku: the two ticks of Settings → Torrents, off to start with, since
//! they take them away from a client such as qBittorrent.
//!
//! The registry's keys, and what Windows answers for them, are Fuzen-Kit's (`fuzen_launch::file_associations`, since
//! 0.3.49). This module says what Tsundoku opens and which of it is ticked. Ticking .torrent files takes them from an app
//! Windows doesn't protect, and unticking gives them back; a magnet link's app, and any app chosen in Windows itself, is
//! only changed by the user, in Windows' Default Apps settings, which the picker walks through. At each start, this copy
//! repairs its registration (its folder moved, say) and takes nothing from another app, or from another copy of Tsundoku
//! that's still there. The uninstaller removes the installed copy's (`--remove-handlers`).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use std::time::Instant;

use fuzen_launch::{
    AppAssociationsSpec, AssociationEntrySpec, AssociationKind, FileAssociationsStatus, ProgIdSpec,
    Registry, ShellAssociation, apply_file_associations, file_associations_status,
    refresh_file_associations, unregister_file_associations,
};

use super::links::MagnetLink;
use super::{AddedTorrents, Origin, RecentRecording, Torrents};
use crate::debug_log::{self, Area};
use crate::pending::files::MAX_FILE_BYTES;
use crate::settings::TorrentHandlers;

/// The argument the uninstaller starts the installed exe with, to remove what it registered.
pub use fuzen_launch::REMOVE_HANDLERS_ARG;

/// Tsundoku's name in Windows' Default Apps settings.
pub const REGISTERED_NAME: &str = "Tsundoku";
const DESCRIPTION: &str =
    "Downloads videos, posts and torrents, and remembers what you already have.";
/// The picker's IDs, `src/torrents.ts` has them too.
const MAGNET: &str = "magnet";
const TORRENT_FILES: &str = ".torrent";
const APP_KEY: &str = r"Software\Tsundoku";
/// Under `APP_KEY` until 0.3.48: the command Tsundoku wrote for `magnet`, which tells it from another app's.
const OLD_MAGNET_RECORD: &str = "MagnetScheme";
/// The shared engine's name for the same.
const MAGNET_RECORD: &str = "UrlSchemeCommand:magnet";

/// What Tsundoku can open for Windows.
pub fn associations_spec() -> AppAssociationsSpec {
    let mut spec = AppAssociationsSpec::new(REGISTERED_NAME, DESCRIPTION);
    spec.exe_name = Some("Tsundoku.exe".to_owned());
    spec.prog_ids = vec![
        ProgIdSpec::new("Tsundoku.Magnet", "Magnet Link"),
        ProgIdSpec::new("Tsundoku.Torrent", "Torrent File"),
    ];
    spec.entries = vec![
        AssociationEntrySpec::url_scheme(MAGNET, "Tsundoku.Magnet").with_label("Magnet Links"),
        AssociationEntrySpec::file_ext(TORRENT_FILES, "Tsundoku.Torrent")
            .with_label(".torrent Files"),
    ];
    spec
}

fn ticked_ids(handlers: TorrentHandlers) -> Vec<String> {
    [
        (handlers.magnet, MAGNET),
        (handlers.torrent_files, TORRENT_FILES),
    ]
    .into_iter()
    .filter(|(ticked, _)| *ticked)
    .map(|(_, id)| id.to_owned())
    .collect()
}

/// Registers `exe` for what's ticked and lets go of the rest. For when the user changes the ticks.
pub fn apply(registry: &dyn Registry, exe: &Path, handlers: TorrentHandlers) -> io::Result<()> {
    rename_old_record(registry)?;
    apply_file_associations(registry, &associations_spec(), exe, &ticked_ids(handlers))
}

/// Repairs the registration at the start, taking nothing from another app. Whether anything was written.
pub fn refresh(registry: &dyn Registry, exe: &Path, handlers: TorrentHandlers) -> io::Result<bool> {
    rename_old_record(registry)?;
    let ticked = ticked_ids(handlers);
    refresh_file_associations(
        registry,
        &associations_spec(),
        exe,
        Some(&ticked),
        None,
        false,
    )
}

/// Removes what `exe` registered, and nothing of another copy's or another app's.
pub fn unregister(registry: &dyn Registry, exe: &Path) -> io::Result<()> {
    rename_old_record(registry)?;
    unregister_file_associations(registry, &associations_spec(), exe)
}

/// Who Windows opens them with now, for the picker.
pub fn status(
    registry: &dyn Registry,
    exe: &Path,
    handlers: TorrentHandlers,
) -> FileAssociationsStatus {
    let ticked = ticked_ids(handlers);
    file_associations_status(
        registry,
        &associations_spec(),
        exe,
        Some(&ticked),
        None,
        false,
    )
}

/// Without it, the shared engine would take the `magnet` keys Tsundoku wrote before for another app's.
fn rename_old_record(registry: &dyn Registry) -> io::Result<()> {
    let Some(command) = registry.get(APP_KEY, OLD_MAGNET_RECORD) else {
        return Ok(());
    };
    if registry.get(APP_KEY, MAGNET_RECORD).is_none() {
        registry.set(APP_KEY, MAGNET_RECORD, &command)?;
    }
    registry.remove_value(APP_KEY, OLD_MAGNET_RECORD)
}

/// Windows' registry as Tsundoku Dev sees it: it can say who opens what, and never changes it.
pub struct ReadOnlyRegistry<R>(pub R);

impl<R> ReadOnlyRegistry<R> {
    fn refuse() -> io::Result<()> {
        Err(io::Error::other(
            "Tsundoku Dev never opens magnet links or torrent files from Windows",
        ))
    }
}

impl<R: Registry> Registry for ReadOnlyRegistry<R> {
    fn get(&self, key: &str, name: &str) -> Option<String> {
        self.0.get(key, name)
    }

    fn get_hklm(&self, key: &str, name: &str) -> Option<String> {
        self.0.get_hklm(key, name)
    }

    fn key_exists(&self, key: &str) -> bool {
        self.0.key_exists(key)
    }

    fn key_exists_hklm(&self, key: &str) -> bool {
        self.0.key_exists_hklm(key)
    }

    fn resolve_association(&self, kind: AssociationKind, target: &str) -> ShellAssociation {
        self.0.resolve_association(kind, target)
    }

    fn is_empty(&self, key: &str) -> bool {
        self.0.is_empty(key)
    }

    fn subkeys(&self, key: &str) -> Vec<String> {
        self.0.subkeys(key)
    }

    fn value_names(&self, key: &str) -> Vec<String> {
        self.0.value_names(key)
    }

    fn set(&self, _key: &str, _name: &str, _data: &str) -> io::Result<()> {
        Self::refuse()
    }

    fn remove_value(&self, _key: &str, _name: &str) -> io::Result<()> {
        Self::refuse()
    }

    fn remove_key(&self, _key: &str) -> io::Result<()> {
        Self::refuse()
    }

    fn changed(&self) {}
}

/// What a launch was handed by Windows: a magnet link clicked, or a file opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened {
    Magnet(String),
    File(PathBuf),
}

/// What a launch's arguments (the exe first) hand Tsundoku to open: a single argument that's a magnet link, or the path
/// of an existing file. Anything else (no argument, several, a switch, a path to nothing) is nothing; whether a file
/// is a torrent is told when it's read.
pub fn opened_in(args: &[String]) -> Option<Opened> {
    let [_, argument] = args else {
        return None;
    };
    let argument = argument.trim();
    if MagnetLink::parse(argument).is_some() {
        return Some(Opened::Magnet(argument.to_owned()));
    }
    if argument.starts_with('-') {
        return None;
    }
    let path = PathBuf::from(argument);
    (path.is_absolute() && path.is_file()).then_some(Opened::File(path))
}

/// Normalizes a path for case-insensitive Windows comparison without touching the filesystem.
fn plain_normalized_path(path: &Path) -> String {
    let text = path.display().to_string();
    text.strip_prefix(r"\\?\")
        .unwrap_or(&text)
        .replace('/', r"\")
        .to_lowercase()
}

/// Canonicalizes (when present on disk) and normalizes a path for case-insensitive race deduplication.
pub(super) fn normalized_path(path: &Path) -> String {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    plain_normalized_path(&resolved)
}

impl Torrents {
    /// At the start: this copy's registration, repaired for what's ticked.
    pub(super) fn refresh_handlers(&self) {
        let handlers = self.settings.get().torrents.handlers;
        match refresh(self.registry.as_ref(), &self.exe, handlers) {
            Ok(true) => debug_log::write(
                Area::Torrents,
                format_args!("registration with Windows repaired"),
            ),
            Ok(false) => {}
            Err(error) => debug_log::write(
                Area::Torrents,
                format_args!("couldn't repair the registration with Windows: {error}"),
            ),
        }
    }

    /// Registers this copy for what's ticked, and lets go of the rest.
    pub(super) fn apply_handlers(&self, handlers: TorrentHandlers) -> io::Result<()> {
        apply(self.registry.as_ref(), &self.exe, handlers)?;
        debug_log::write(
            Area::Torrents,
            format_args!(
                "registered with Windows for: {}",
                match ticked_ids(handlers).as_slice() {
                    [] => "nothing".to_owned(),
                    ids => ids.join(", "),
                }
            ),
        );
        Ok(())
    }

    /// Take Back and Use This Copy: registers this copy again for what's ticked.
    pub fn reapply_handlers(&self) -> io::Result<()> {
        self.apply_handlers(self.settings.get().torrents.handlers)
    }

    /// Who Windows opens magnet links and .torrent files with now, for Settings → Torrents.
    pub fn handlers_status(&self) -> FileAssociationsStatus {
        let handlers = self.settings.get().torrents.handlers;
        status(self.registry.as_ref(), &self.exe, handlers)
    }

    /// Adds what Windows opened with Tsundoku, as a pasted magnet link or a dropped .torrent file is, started once
    /// read when Download Right Away says so, as the clipboard shortcut's are. A file that isn't a torrent, or one
    /// just adopted from the browser, is left alone: `None`, as for nothing added.
    pub fn add_opened(&self, opened: &Opened) -> Option<AddedTorrents> {
        self.add_opened_at(opened, Instant::now())
    }

    pub(super) fn add_opened_at(&self, opened: &Opened, now: Instant) -> Option<AddedTorrents> {
        match opened {
            Opened::Magnet(link) => self
                .insert_magnets(std::slice::from_ref(link), Origin::Opened, false)
                .ok(),
            Opened::File(path) => {
                let name = path.file_name().map_or_else(
                    || path.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                );
                let norm = normalized_path(path);
                if self.is_recently_adopted_path(&norm, now) {
                    debug_log::write(
                        Area::Torrents,
                        format_args!(
                            "{name} opened with Tsundoku, silently ignored: recently adopted from browser"
                        ),
                    );
                    return None;
                }
                let bytes = fs::metadata(path)
                    .ok()
                    .filter(|metadata| metadata.len() <= MAX_FILE_BYTES)
                    .and_then(|_| fs::read(path).ok());
                match bytes.map(|bytes| self.engine.read_file(&bytes)) {
                    Some(Ok(contents)) => {
                        if self.is_recently_adopted_hashes(
                            contents.v1.as_deref(),
                            contents.v2.as_deref(),
                            now,
                        ) {
                            debug_log::write(
                                Area::Torrents,
                                format_args!(
                                    "{name} opened with Tsundoku, silently ignored: recently adopted from browser"
                                ),
                            );
                            return None;
                        }
                        self.add_read_inner(
                            &name,
                            Ok(contents),
                            Origin::Opened,
                            None,
                            false,
                            Some(RecentRecording::OpenedFile {
                                path: norm,
                                at: now,
                            }),
                        )
                        .ok()
                        .map(|(added, _)| added)
                    }
                    _ => {
                        debug_log::write(
                            Area::Torrents,
                            format_args!("{name} opened with Tsundoku, left alone: not a torrent"),
                        );
                        None
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use fuzen_launch::{AssociationOwnerKind, FakeRegistry};

    use super::*;

    const EXE: &str = r"C:\Users\Someone\AppData\Local\Tsundoku\Tsundoku.exe";
    const MAGNET_COMMAND: &str = r"Software\Classes\magnet\shell\open\command";
    const TORRENT_TYPE: &str = r"Software\Classes\.torrent";
    const BOTH: TorrentHandlers = TorrentHandlers {
        magnet: true,
        torrent_files: true,
    };

    fn command(exe: &str) -> String {
        format!("\"{exe}\" \"%1\"")
    }

    /// What 0.3.48 wrote with both switches on.
    fn registered_by_0_3_48(exe: &str) -> FakeRegistry {
        let registry = FakeRegistry::default();
        let command = command(exe);
        for (key, name, data) in [
            (r"Software\Classes\Tsundoku.Magnet", "", "Magnet Link"),
            (r"Software\Classes\Tsundoku.Magnet", "URL Protocol", ""),
            (
                r"Software\Classes\Tsundoku.Magnet\shell\open\command",
                "",
                &command,
            ),
            (r"Software\Classes\Tsundoku.Torrent", "", "Torrent File"),
            (
                r"Software\Classes\Tsundoku.Torrent\shell\open\command",
                "",
                &command,
            ),
            (r"Software\Classes\magnet", "", "URL:Magnet Link"),
            (MAGNET_COMMAND, "", &command),
            (TORRENT_TYPE, "", "Tsundoku.Torrent"),
            (
                r"Software\Classes\.torrent\OpenWithProgids",
                "Tsundoku.Torrent",
                "",
            ),
            (APP_KEY, OLD_MAGNET_RECORD, &command),
            (
                r"Software\Tsundoku\Capabilities",
                "ApplicationName",
                "Tsundoku",
            ),
            (
                r"Software\Tsundoku\Capabilities\URLAssociations",
                "magnet",
                "Tsundoku.Magnet",
            ),
            (
                r"Software\Tsundoku\Capabilities\FileAssociations",
                ".torrent",
                "Tsundoku.Torrent",
            ),
            (
                r"Software\RegisteredApplications",
                "Tsundoku",
                r"Software\Tsundoku\Capabilities",
            ),
        ] {
            registry.set(key, name, data).unwrap();
        }
        registry
    }

    fn nothing_is_left(registry: &FakeRegistry) {
        for key in [
            r"Software\Classes\Tsundoku.Magnet",
            r"Software\Classes\Tsundoku.Torrent",
            r"Software\Classes\Applications\Tsundoku.exe",
            r"Software\Classes\magnet",
            TORRENT_TYPE,
            APP_KEY,
        ] {
            assert!(!registry.key_exists(key), "{key}");
        }
        assert_eq!(
            registry.get(r"Software\RegisteredApplications", "Tsundoku"),
            None
        );
    }

    #[test]
    fn an_earlier_versions_registration_is_carried_over() {
        let registry = registered_by_0_3_48(EXE);
        let exe = Path::new(EXE);
        refresh(&registry, exe, BOTH).unwrap();
        let entries = status(&registry, exe, BOTH).entries;
        assert_eq!(entries.len(), 2);
        for entry in entries {
            assert_eq!(
                entry.owner_kind,
                AssociationOwnerKind::ThisAppDirect,
                "{}",
                entry.id
            );
        }
        apply(&registry, exe, TorrentHandlers::default()).unwrap();
        nothing_is_left(&registry);
    }

    #[test]
    fn uninstalling_removes_an_earlier_versions_registration() {
        let registry = registered_by_0_3_48(EXE);
        unregister(&registry, Path::new(EXE)).unwrap();
        nothing_is_left(&registry);
    }

    #[test]
    fn a_moved_copy_follows_and_one_that_is_still_there_keeps_it() {
        let folder = tempfile::tempdir().unwrap();
        let other = folder.path().join("Tsundoku.exe");
        let registry = registered_by_0_3_48(&other.display().to_string());
        let exe = Path::new(EXE);
        std::fs::write(&other, b"").unwrap();
        assert!(!refresh(&registry, exe, BOTH).unwrap());
        std::fs::remove_file(&other).unwrap();
        assert!(refresh(&registry, exe, BOTH).unwrap());
        assert_eq!(registry.get(MAGNET_COMMAND, ""), Some(command(EXE)));
        assert!(!refresh(&registry, exe, BOTH).unwrap(), "all in place");
    }

    #[test]
    fn ticking_takes_torrent_files_and_leaves_another_apps_magnet_links() {
        let registry = FakeRegistry::default();
        let theirs = command(r"C:\Program Files\qBittorrent\qbittorrent.exe");
        for (key, data) in [
            (r"Software\Classes\qBittorrent.File", "Torrent File"),
            (TORRENT_TYPE, "qBittorrent.File"),
            (r"Software\Classes\magnet", "URL:Magnet link"),
            (MAGNET_COMMAND, &theirs),
        ] {
            registry.set(key, "", data).unwrap();
        }
        let exe = Path::new(EXE);

        // A start takes nothing.
        refresh(&registry, exe, BOTH).unwrap();
        assert_eq!(
            registry.get(TORRENT_TYPE, "").as_deref(),
            Some("qBittorrent.File")
        );

        apply(&registry, exe, BOTH).unwrap();
        assert_eq!(
            registry.get(TORRENT_TYPE, "").as_deref(),
            Some("Tsundoku.Torrent")
        );
        assert_eq!(registry.get(MAGNET_COMMAND, ""), Some(theirs.clone()));

        apply(&registry, exe, TorrentHandlers::default()).unwrap();
        assert_eq!(
            registry.get(TORRENT_TYPE, "").as_deref(),
            Some("qBittorrent.File")
        );
        assert_eq!(registry.get(MAGNET_COMMAND, ""), Some(theirs));
    }

    #[test]
    fn dev_changes_nothing() {
        let registry = ReadOnlyRegistry(FakeRegistry::default());
        assert!(apply(&registry, Path::new(EXE), BOTH).is_err());
        assert_eq!(registry.0.change_count(), 0);
        assert!(!registry.key_exists(APP_KEY));
    }

    #[test]
    fn takes_a_magnet_link_or_an_existing_file_and_nothing_else() {
        let args = |argument: &str| vec![EXE.to_owned(), argument.to_owned()];
        let magnet = "magnet:?xt=urn:btih:e4f19cf636409b72571766c2ae89c98fc21a109d&dn=Ubuntu";
        assert_eq!(
            opened_in(&args(magnet)),
            Some(Opened::Magnet(magnet.to_owned()))
        );
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("Ubuntu.torrent");
        std::fs::write(&file, b"d4:infoe").unwrap();
        assert_eq!(
            opened_in(&args(&file.display().to_string())),
            Some(Opened::File(file.clone()))
        );
        for junk in [
            "magnet:?dn=No+Hash",
            "https://example.com/a.torrent",
            "--in-tray",
            "tsundoku://add?url=x",
            "Ubuntu.torrent",
            r"C:\Nowhere\missing.torrent",
            "",
        ] {
            assert_eq!(opened_in(&args(junk)), None, "{junk}");
        }
        assert_eq!(
            opened_in(&args(&folder.path().display().to_string())),
            None,
            "a folder"
        );
        assert_eq!(opened_in(&[EXE.to_owned()]), None);
        assert_eq!(
            opened_in(&[EXE.to_owned(), magnet.to_owned(), magnet.to_owned()]),
            None,
            "one argument only"
        );
    }
}
