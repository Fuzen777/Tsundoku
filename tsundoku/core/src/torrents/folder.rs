//! .torrent files saved in a folder (Settings → Torrents → Add from a Folder, off to start with; the user's Downloads
//! folder unless another is picked): each one saved there, by a browser say, is added by itself, as a copied magnet
//! link is (announced, and started when Download Right Away says so), and stays where it is, or goes to the Recycle
//! Bin when Settings says so. Subfolders aren't looked in.
//!
//! Only files that arrive while it's on are taken. When it's turned on (or another folder is picked, or what it
//! remembers is gone), the .torrent files already there are remembered and left alone; so is each file taken since,
//! or left alone for being no torrent, here already or downloaded before. That's kept in `folder.json` beside the
//! torrents' metadata, so a file saved while Tsundoku was closed is taken at the next start, and one left in place is
//! never taken twice. A file is known by its name, size and time of last change: a dated rule wouldn't do, since a
//! file copied or moved in keeps the dates it had.
//!
//! A browser writes a download under a temporary name and renames it at the end, so only names ending in ".torrent"
//! are read; one that doesn't read as a torrent yet (Firefox's empty placeholder, a copy under way) is read again at
//! each look while it changes, and left alone as no torrent once it hasn't changed for `SETTLE`. A folder that's gone
//! (an unplugged drive) is looked for again at each look, and what arrived meanwhile is taken once it's back.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{Origin, SITE, Torrents};
use crate::atomic_file;
use crate::debug_log::{self, Area};
use crate::pending::files::MAX_FILE_BYTES;
use crate::settings::TorrentFolderSettings;
use crate::sync::lock;

/// How often the folder is looked at.
pub const LOOK_EVERY: Duration = Duration::from_secs(2);

/// How long a .torrent file that doesn't read as a torrent is given, unchanged, before it's left alone as no torrent.
pub const SETTLE: Duration = Duration::from_secs(10);

/// How long a newly arrived .torrent file stays on disk after being added before moving to the Recycle Bin, so a
/// browser launching "Open with Tsundoku" does not hit a missing-file error.
pub const RECYCLE_SETTLE: Duration = Duration::from_secs(2);

/// Whether a Recycle Bin error looks like a transient sharing violation or access lock that should be retried.
/// `unpack::files::recycle` formats `SHFileOperationW` codes into `io::Error::other("... (0x...)")`, so check both
/// structured OS errors and those hex markers.
pub(crate) fn is_retryable_recycle_error(error: &io::Error, path: &Path) -> bool {
    if error.kind() == io::ErrorKind::NotFound || !path.exists() {
        return false;
    }
    if error.kind() == io::ErrorKind::PermissionDenied
        || error.kind() == io::ErrorKind::WouldBlock
        || matches!(error.raw_os_error(), Some(5 | 32 | 33))
    {
        return true;
    }
    if error.kind() == io::ErrorKind::Other {
        let text = error.to_string().to_ascii_lowercase();
        return ["(0x5)", "(0x20)", "(0x21)", "(0x78)"]
            .iter()
            .any(|code| text.contains(code));
    }
    false
}

/// The file in the torrents' metadata folder that remembers the files known.
const KEPT_FILE: &str = "folder.json";

/// Moves a file to the Recycle Bin. The app's is Windows' own (`SystemRecycleBin`); tests use a fake.
pub trait RecycleBin: Send + Sync {
    fn recycle(&self, path: &Path) -> io::Result<()>;
}

/// Windows' Recycle Bin, as archive unpacking uses it.
pub struct SystemRecycleBin;

impl RecycleBin for SystemRecycleBin {
    fn recycle(&self, path: &Path) -> io::Result<()> {
        crate::unpack::recycle(&[path])
    }
}

/// What Settings → Torrents says of the folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TorrentFolderStatus {
    /// The folder, as a full path: the one picked, else the user's Downloads folder. `None` when there's neither.
    pub folder: Option<String>,
    pub state: TorrentFolderState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum TorrentFolderState {
    /// The switch is off.
    Off,
    /// The folder is looked at, every `LOOK_EVERY`.
    Looking,
    /// The folder isn't there (a drive unplugged, a folder moved): it's looked for at each look.
    Missing,
}

/// A file in the folder, as it's told apart: a file rewritten under the same name is another one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KnownFile {
    name: String,
    size: u64,
    /// Its last change, in milliseconds since 1970; 0 when the drive doesn't say.
    modified: i64,
}

/// What's remembered of the folder, in `KEPT_FILE`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    /// The folder these are in, as looked at.
    folder: String,
    /// The .torrent files there that are left alone: there when it was turned on, or taken or left alone since.
    files: Vec<KnownFile>,
}

/// The folder's look, between looks.
#[derive(Default)]
pub(super) struct FolderWatch {
    /// What's remembered, once read from `KEPT_FILE` (`loaded`); `None` while it's off or before its first look.
    kept: Option<Kept>,
    loaded: bool,
    /// Files that didn't read as torrents yet, by name: as they were, and since when they were so.
    unsettled: HashMap<String, (KnownFile, Instant)>,
    /// Files already added whose move to the Recycle Bin waits `RECYCLE_SETTLE`, by name.
    pending_recycle: HashMap<String, (KnownFile, Instant)>,
    state: Option<TorrentFolderState>,
}

/// What came of a file read.
enum Outcome {
    /// Added, or left alone for good: remembered, never read again while it's there unchanged.
    Done,
    /// Not whole yet, or its torrent couldn't be kept: read again at the next look.
    NotYet,
}

impl Torrents {
    /// What Settings → Torrents says of the folder: which it is, and whether it's looked at.
    pub fn folder_status(&self) -> TorrentFolderStatus {
        let settings = self.settings.get().torrents.folder;
        let folder = folder_of(&settings).map(|folder| folder.display().to_string());
        let state = if settings.on {
            lock(&self.folder)
                .state
                .filter(|state| *state != TorrentFolderState::Off)
                .unwrap_or(TorrentFolderState::Looking)
        } else {
            TorrentFolderState::Off
        };
        TorrentFolderStatus { folder, state }
    }

    /// Looks at the folder once: remembers what's there when it was just turned on or another folder was picked, and
    /// otherwise reads each .torrent file that arrived since the last look. `now` tells how long an unreadable file
    /// has stayed so.
    pub(super) fn look_in_folder(&self, now: Instant) {
        let settings = self.settings.get().torrents.folder;
        let mut watch = lock(&self.folder);
        if !watch.loaded {
            watch.loaded = true;
            watch.kept = fs::read(self.store.folder().join(KEPT_FILE))
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        }
        if !settings.on {
            if watch.kept.take().is_some() {
                let _ = fs::remove_file(self.store.folder().join(KEPT_FILE));
                debug_log::write(
                    Area::Torrents,
                    format_args!("Files from a folder turned off"),
                );
            }
            watch.unsettled.clear();
            watch.pending_recycle.clear();
            watch.state = Some(TorrentFolderState::Off);
            return;
        }
        let Some(folder) = folder_of(&settings) else {
            watch.state = Some(TorrentFolderState::Missing);
            return;
        };
        let Ok(listed) = torrent_files_in(&folder) else {
            if watch.state != Some(TorrentFolderState::Missing) {
                debug_log::write(
                    Area::Torrents,
                    format_args!(
                        "{} isn't there: looked for again at each look",
                        folder.display()
                    ),
                );
            }
            watch.state = Some(TorrentFolderState::Missing);
            return;
        };
        watch.state = Some(TorrentFolderState::Looking);
        let shown = folder.display().to_string();
        let FolderWatch {
            kept,
            unsettled,
            pending_recycle,
            ..
        } = &mut *watch;
        // Just turned on, another folder, or nothing remembered: what's there now is left alone.
        let Some(kept) = kept.as_mut().filter(|kept| kept.folder == shown) else {
            debug_log::write(
                Area::Torrents,
                format_args!(
                    "Files from {shown}: the {} .torrent files there already are left alone",
                    listed.len()
                ),
            );
            let remembered = Kept {
                folder: shown,
                files: listed,
            };
            self.keep_folder_files(&remembered);
            *kept = Some(remembered);
            unsettled.clear();
            pending_recycle.clear();
            return;
        };
        if !settings.recycle {
            pending_recycle.clear();
        }
        let mut recycled_names = HashSet::new();
        if settings.recycle {
            pending_recycle.retain(|_, (known, _)| listed.contains(known));
            let due: Vec<(String, KnownFile, Instant)> = pending_recycle
                .iter()
                .filter(|(_, (_, since))| now.saturating_duration_since(*since) >= RECYCLE_SETTLE)
                .map(|(name, (known, since))| (name.clone(), known.clone(), *since))
                .collect();
            for (name, known, since) in due {
                pending_recycle.remove(&name);
                let path = folder.join(&name);
                match self.recycle_bin.recycle(&path) {
                    Ok(()) => {
                        debug_log::write(
                            Area::Torrents,
                            format_args!("{name} moved to the Recycle Bin"),
                        );
                        recycled_names.insert(name);
                    }
                    Err(error) => {
                        if is_retryable_recycle_error(&error, &path)
                            && now.saturating_duration_since(since) < RECYCLE_SETTLE + SETTLE
                        {
                            pending_recycle.insert(name, (known, since));
                        } else {
                            debug_log::write(
                                Area::Torrents,
                                format_args!(
                                    "{name} stays in the folder: the Recycle Bin refused it ({error})"
                                ),
                            );
                        }
                    }
                }
            }
        }
        let mut changed = false;
        for file in &listed {
            if kept.files.contains(file) {
                continue;
            }
            match self.take_from_folder(
                &folder.join(&file.name),
                file,
                now,
                unsettled,
                pending_recycle,
                &settings,
            ) {
                Outcome::Done => {
                    kept.files.push(file.clone());
                    changed = true;
                }
                Outcome::NotYet => {}
            }
        }
        // Files gone (sent to the Recycle Bin, moved, deleted) are forgotten, so what's remembered stays as small as
        // what's there.
        let before = kept.files.len();
        kept.files
            .retain(|file| listed.contains(file) && !recycled_names.contains(&file.name));
        unsettled.retain(|name, _| listed.iter().any(|file| file.name == *name));
        pending_recycle
            .retain(|name, (known, _)| listed.contains(known) && !recycled_names.contains(name));
        if changed || kept.files.len() != before {
            self.keep_folder_files(kept);
        }
    }

    /// Reads a .torrent file that arrived: added as a copied magnet link is unless its torrent is here already or was
    /// downloaded before, then sent to the Recycle Bin when Settings says so. One that doesn't read as a torrent is
    /// given `SETTLE` unchanged before it's left alone.
    fn take_from_folder(
        &self,
        path: &Path,
        file: &KnownFile,
        now: Instant,
        unsettled: &mut HashMap<String, (KnownFile, Instant)>,
        pending_recycle: &mut HashMap<String, (KnownFile, Instant)>,
        settings: &TorrentFolderSettings,
    ) -> Outcome {
        let name = &file.name;
        if file.size > MAX_FILE_BYTES {
            debug_log::write(
                Area::Torrents,
                format_args!("{name} in the folder left alone: larger than a .torrent file can be"),
            );
            return Outcome::Done;
        }
        // Read whole: as large as it was listed, and a torrent.
        let read = fs::read(path)
            .ok()
            .filter(|bytes| bytes.len() as u64 == file.size)
            .and_then(|bytes| self.engine.read_file(&bytes).ok());
        let Some(contents) = read else {
            let settled = unsettled.get(name).is_some_and(|(known, since)| {
                known == file && now.duration_since(*since) >= SETTLE
            });
            if settled {
                unsettled.remove(name);
                debug_log::write(
                    Area::Torrents,
                    format_args!("{name} in the folder left alone: not a torrent"),
                );
                return Outcome::Done;
            }
            if unsettled.get(name).is_none_or(|(known, _)| known != file) {
                unsettled.insert(name.clone(), (file.clone(), now));
            }
            return Outcome::NotYet;
        };
        unsettled.remove(name);
        if matches!(self.history.last_download(SITE, contents.id()), Ok(Some(_))) {
            debug_log::write(
                Area::Torrents,
                format_args!(
                    "{name} in the folder left alone: {} was downloaded before",
                    contents.id()
                ),
            );
            return Outcome::Done;
        }
        match self.add_read(name, Ok(contents), Origin::Folder, None, false) {
            Ok(added) if added.added > 0 => {
                if settings.recycle {
                    pending_recycle.insert(name.clone(), (file.clone(), now));
                }
                Outcome::Done
            }
            // Here already: `add_read` said so.
            Ok(_) => Outcome::Done,
            Err(error) => {
                debug_log::write(
                    Area::Torrents,
                    format_args!(
                        "{name} in the folder couldn't be added, tried again at the next look: {error}"
                    ),
                );
                Outcome::NotYet
            }
        }
    }

    /// Writes what's remembered of the folder. Failing, it's remembered while the app runs.
    fn keep_folder_files(&self, kept: &Kept) {
        let written = serde_json::to_vec(kept)
            .map_err(io::Error::other)
            .and_then(|json| {
                atomic_file::write_atomically(&self.store.folder().join(KEPT_FILE), &json)
            });
        if let Err(error) = written {
            debug_log::write(
                Area::Torrents,
                format_args!("couldn't keep what's known of the folder: {error}"),
            );
        }
    }
}

/// The folder Settings → Torrents gives: the one picked, else the user's Downloads folder.
fn folder_of(settings: &TorrentFolderSettings) -> Option<PathBuf> {
    match &settings.folder {
        Some(folder) => Some(PathBuf::from(folder)),
        None => dirs::download_dir(),
    }
}

/// The files in a folder whose names end in ".torrent", not those in its subfolders. Fails when the folder can't be
/// read.
fn torrent_files_in(folder: &Path) -> io::Result<Vec<KnownFile>> {
    const ENDING: &[u8] = b".torrent";
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let bytes = name.as_bytes();
        if bytes.len() <= ENDING.len()
            || !bytes[bytes.len() - ENDING.len()..].eq_ignore_ascii_case(ENDING)
        {
            continue;
        }
        // Following a link, as Windows' own folder views do.
        let Ok(metadata) = fs::metadata(entry.path()) else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let modified = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |since| {
                i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
            });
        files.push(KnownFile {
            name,
            size: metadata.len(),
            modified,
        });
    }
    Ok(files)
}
