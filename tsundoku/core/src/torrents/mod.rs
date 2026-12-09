//! Torrents: magnet links and .torrent files, each in the list from the moment it's added until it's removed, apart
//! from the pending links (Pending and Downloads never show one). A torrent is known by its info hash, as the site
//! "torrent" with the hash as its ID: the v1 hash when it has one, else the v2 hash. v1, hybrid and v2-only torrents
//! are all read, and one added again by either of its hashes is the same torrent. A .torrent file holds its file list and is ready at once; a magnet link's is
//! asked of its peers (Getting File List), several links at once on threads of their own, each given 3 minutes before
//! it needs attention as no peers found. Reading asks for the file list only: no listening port, nothing uploaded.
//! The list is kept in `tsundoku.db` and each torrent's metadata in the data folder (`store`), so a torrent's
//! download never asks for it again.
//!
//! The engine is behind `TorrentEngine` (`engine`): the app answers it with libtorrent (the `tsundoku-libtorrent`
//! crate), tests with a fake. `links` reads magnet links without it.

mod engine;
pub mod links;
mod store;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use ts_rs::TS;

pub use self::engine::{TorrentContents, TorrentEngine, TorrentError, TorrentFile};
use self::links::MagnetLink;
use self::store::TorrentStore;
use crate::cancel::CancelToken;
use crate::change_notices::{self, ChangeNotices};
use crate::database::Database;
use crate::debug_log::{self, Area};
use crate::downloads::DownloadError;
use crate::metadata::{FileContents, SharedFile, VideoInfo};
use crate::rules::{self, Destination, RuleSubject};
use crate::settings::SettingsStore;
use crate::sync::lock;

/// How many magnet links have their file lists read at once.
pub const READS_AT_ONCE: usize = 4;

/// How long a magnet link's peers are given to send its file list, after which it needs attention. It isn't read
/// again by itself.
pub const READ_WAIT: Duration = Duration::from_secs(180);

/// The site a torrent is known by in the rules and the history, its info hash being its ID.
pub const SITE: &str = "torrent";

/// The site as people know it.
pub const SITE_NAME: &str = "Torrent";

/// How long the torrents-changed notices wait after one before sending the next.
const CHANGE_GAP: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum TorrentState {
    /// A magnet link whose file list is asked of its peers, or waits its turn to be (`Torrent::reading_since`).
    GettingFileList,
    /// Its files are known.
    Ready,
    /// Its files couldn't be read: `Torrent::problem` says why.
    NeedsAttention,
}

/// A torrent, as the Torrents view shows it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Torrent {
    #[ts(type = "number")]
    pub id: i64,
    /// What tells it apart, and its ID: the v1 info hash in lowercase hex when it has one, else the v2 one. `None` for
    /// a dropped file that isn't a torrent.
    pub info_hash: Option<String>,
    /// Its v1 info hash (SHA-1), for a v1 or a hybrid torrent, as far as is known yet.
    pub v1_hash: Option<String>,
    /// Its v2 info hash (SHA-256), for a v2 or a hybrid torrent, as far as is known yet.
    pub v2_hash: Option<String>,
    /// The magnet link it was added by. `None` for a .torrent file.
    pub link: Option<String>,
    /// Its name: the torrent's own once read, else the one its magnet link gives, or the dropped file's. `None` when
    /// there's none yet.
    pub name: Option<String>,
    pub state: TorrentState,
    /// Why it needs attention.
    pub problem: Option<TorrentError>,
    /// While its file list is read: when that started, in milliseconds since 1970. `None` while it waits its turn.
    #[ts(type = "number | null")]
    pub reading_since: Option<i64>,
    /// Once read: the torrent as a shared folder is described (`VideoInfo::shared_files` with its ticks), for the
    /// rules, the file picker and the history.
    pub video: Option<VideoInfo>,
    /// Once read: where the rules send it.
    pub destination: Option<Destination>,
    /// A folder picked for it instead of the one the rules give, as a full path.
    pub folder: Option<String>,
    /// A rule picked for it, by its ID, which decides what it sets before any other rule.
    pub rule_id: Option<String>,
    /// In seconds since 1970.
    #[ts(type = "number")]
    pub added_at: i64,
    /// A magnet link copied in another app and caught by the clipboard watcher.
    pub copied: bool,
}

/// What adding torrents did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AddedTorrents {
    pub added: u32,
    /// Torrents here already by the same info hash, whether added by a magnet link or a file, left as they were.
    pub already_here: u32,
}

/// Told when the torrents change, to pass them on to the UI.
pub trait TorrentListener: Send + Sync {
    fn changed(&self, torrents: &[Torrent]);

    /// A magnet link copied in another app had its file list read. The app notifies the user while its window is
    /// hidden.
    fn copied_magnet_read(&self, _torrent: &Torrent) {}
}

/// What the torrents use.
pub struct TorrentServices {
    pub database: Arc<Database>,
    /// The rules and the download folder, which give a torrent its folder.
    pub settings: Arc<SettingsStore>,
    pub engine: Arc<dyn TorrentEngine>,
    pub listener: Arc<dyn TorrentListener>,
    /// Where each torrent's metadata is kept: the data folder's `torrents\`.
    pub metadata_folder: PathBuf,
}

/// A torrent as it's kept.
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    id: i64,
    /// Its v1 and v2 info hashes, as far as they're known: a magnet link may name one of a hybrid torrent's two.
    v1: Option<String>,
    v2: Option<String>,
    link: Option<String>,
    /// Empty when there's none yet.
    name: String,
    state: TorrentState,
    problem: Option<TorrentError>,
    /// Once read: every file, with its tick.
    files: Option<Vec<SharedFile>>,
    private: bool,
    folder: Option<String>,
    rule_id: Option<String>,
    added_at: i64,
    origin: Origin,
}

impl Entry {
    /// Its ID: the v1 hash when it's known, else the v2 hash.
    fn hash(&self) -> Option<&str> {
        self.v1.as_deref().or(self.v2.as_deref())
    }

    /// Whether it's the torrent of these hashes, by either of them.
    fn is_torrent(&self, v1: Option<&str>, v2: Option<&str>) -> bool {
        let same = |mine: Option<&str>, theirs: Option<&str>| mine.is_some() && mine == theirs;
        same(self.v1.as_deref(), v1) || same(self.v2.as_deref(), v2)
    }
}

/// Where a torrent came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    /// A magnet link pasted, typed, dropped or sent by the clipboard shortcut.
    Added,
    /// A magnet link copied in another app and caught by the clipboard watcher.
    Copied,
    /// A .torrent file dropped on the window.
    File,
}

impl Origin {
    /// Where a torrent came from, as the debug log says it.
    fn described(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Copied => "copied, caught by the clipboard watcher",
            Self::File => "dropped as a .torrent file",
        }
    }
}

/// A file list being read.
struct Reading {
    cancel: CancelToken,
    /// In milliseconds since 1970.
    since: i64,
}

/// A torrent the last Remove took, with its metadata, for Undo to put back.
struct Removed {
    entry: Entry,
    metadata: Option<Vec<u8>>,
}

#[derive(Default)]
struct Contents {
    entries: Vec<Entry>,
    /// The file lists being read, by the torrent's ID.
    reading: HashMap<i64, Reading>,
    /// How many threads read file lists now, `READS_AT_ONCE` at most.
    readers: usize,
    /// What the last Remove took, oldest first.
    removed: Vec<Removed>,
}

/// A magnet link's turn to have its file list read.
struct Turn {
    id: i64,
    link: String,
    cancel: CancelToken,
}

pub struct Torrents {
    /// Itself, for the threads it starts to read file lists.
    me: Weak<Self>,
    state: Mutex<Contents>,
    store: TorrentStore,
    settings: Arc<SettingsStore>,
    engine: Arc<dyn TorrentEngine>,
    listener: Arc<dyn TorrentListener>,
    notices: ChangeNotices,
}

impl Torrents {
    /// Loads the saved torrents and reads the file lists of those not read yet: one being read when the app closed is
    /// read again.
    pub fn open(services: TorrentServices) -> Result<Arc<Self>, DownloadError> {
        let store = TorrentStore::new(services.database, services.metadata_folder);
        let entries = store.load()?;
        let torrents = Arc::new_cyclic(|me| Self {
            me: me.clone(),
            state: Mutex::new(Contents {
                entries,
                ..Contents::default()
            }),
            store,
            settings: services.settings,
            engine: services.engine,
            listener: services.listener,
            notices: ChangeNotices::default(),
        });
        let notifying = Arc::downgrade(&torrents);
        thread::spawn(move || {
            change_notices::send_due(
                &notifying,
                |torrents| &torrents.notices,
                |_| CHANGE_GAP,
                Self::send_changes,
            );
        });
        torrents.read_waiting();
        Ok(torrents)
    }

    /// Every torrent, oldest first.
    pub fn list(&self) -> Vec<Torrent> {
        let shown: Vec<(Entry, Option<i64>)> = {
            let state = lock(&self.state);
            state
                .entries
                .iter()
                .map(|entry| {
                    let since = state.reading.get(&entry.id).map(|reading| reading.since);
                    (entry.clone(), since)
                })
                .collect()
        };
        shown
            .into_iter()
            .map(|(entry, since)| self.present(entry, since))
            .collect()
    }

    /// Adds magnet links pasted, typed, dropped or sent by the clipboard shortcut, skipping anything that isn't one and
    /// torrents here already. Their file lists are read at once.
    pub fn add_magnets(&self, links: &[String]) -> Result<AddedTorrents, DownloadError> {
        self.insert_magnets(links, Origin::Added)
    }

    /// Adds magnet links copied in another app (the clipboard watcher), as `add_magnets` does. Once a file list is
    /// read, the listener hears of it, to tell the user while the window is hidden.
    pub fn catch(&self, links: &[String]) -> Result<AddedTorrents, DownloadError> {
        self.insert_magnets(links, Origin::Copied)
    }

    /// Adds a .torrent file dropped on the window, read from its bytes without the network: ready at once, its
    /// metadata kept. A file that isn't a torrent stays, under its name, to say so.
    pub fn add_file(&self, name: &str, bytes: &[u8]) -> Result<AddedTorrents, DownloadError> {
        let read = self.engine.read_file(bytes);
        {
            let mut state = lock(&self.state);
            let mut entry = match read {
                Ok(contents) => {
                    if state.entries.iter().any(|entry| {
                        entry.is_torrent(contents.v1.as_deref(), contents.v2.as_deref())
                    }) {
                        debug_log::write(
                            Area::Torrents,
                            format_args!(
                                "{name} dropped, left out: {} is here already",
                                contents.id()
                            ),
                        );
                        return Ok(AddedTorrents {
                            added: 0,
                            already_here: 1,
                        });
                    }
                    self.store
                        .keep_metadata(contents.id(), &contents.torrent)
                        .map_err(|error| DownloadError::Storage {
                            detail: error.to_string(),
                        })?;
                    Entry {
                        id: 0,
                        files: Some(shared_files_of(&contents)),
                        v1: contents.v1,
                        v2: contents.v2,
                        link: None,
                        name: contents.name,
                        state: TorrentState::Ready,
                        problem: None,
                        private: contents.private,
                        folder: None,
                        rule_id: None,
                        added_at: seconds_since_epoch(),
                        origin: Origin::File,
                    }
                }
                Err(problem) => {
                    if state
                        .entries
                        .iter()
                        .any(|entry| entry.hash().is_none() && entry.name == name)
                    {
                        return Ok(AddedTorrents {
                            added: 0,
                            already_here: 1,
                        });
                    }
                    Entry {
                        id: 0,
                        v1: None,
                        v2: None,
                        link: None,
                        name: name.to_owned(),
                        state: TorrentState::NeedsAttention,
                        problem: Some(problem),
                        files: None,
                        private: false,
                        folder: None,
                        rule_id: None,
                        added_at: seconds_since_epoch(),
                        origin: Origin::File,
                    }
                }
            };
            match self.store.insert(&entry) {
                Ok(id) => entry.id = id,
                Err(error) => {
                    if let Some(hash) = entry.hash() {
                        self.store.forget_metadata(hash);
                    }
                    return Err(error);
                }
            }
            debug_log::write(
                Area::Torrents,
                format_args!(
                    "#{} {name} {}: {}",
                    entry.id,
                    Origin::File.described(),
                    match &entry.problem {
                        Some(problem) => format!("needs attention, {problem}"),
                        None => described_files(&entry),
                    }
                ),
            );
            state.entries.push(entry);
        }
        self.notify();
        Ok(AddedTorrents {
            added: 1,
            already_here: 0,
        })
    }

    /// Removes torrents, stopping the reads of their file lists and deleting their metadata, and keeps them until the
    /// next removal so Undo can put them back (`restore_removed`). How many were removed.
    pub fn remove(&self, ids: &[i64]) -> Result<usize, DownloadError> {
        let count;
        {
            let mut state = lock(&self.state);
            for id in ids {
                if let Some(reading) = state.reading.get(id) {
                    reading.cancel.cancel();
                }
                self.store.delete(*id)?;
            }
            let (removed, kept): (Vec<Entry>, Vec<Entry>) = std::mem::take(&mut state.entries)
                .into_iter()
                .partition(|entry| ids.contains(&entry.id));
            state.entries = kept;
            state.removed = removed
                .into_iter()
                .map(|entry| {
                    let metadata = entry.hash().and_then(|hash| {
                        let metadata = self.store.metadata(hash);
                        self.store.forget_metadata(hash);
                        metadata
                    });
                    debug_log::write(
                        Area::Torrents,
                        format_args!("#{} {} removed", entry.id, shown_name(&entry)),
                    );
                    Removed { entry, metadata }
                })
                .collect();
            count = state.removed.len();
        }
        self.notify();
        Ok(count)
    }

    /// Undo for the last removal: puts its torrents back as they were, with their IDs and metadata, so they take their
    /// places again. One whose file list was being read is read again; one here again by now stays out. How many came
    /// back; the first error is returned once every other one is back.
    pub fn restore_removed(&self) -> Result<usize, DownloadError> {
        let mut restored = 0;
        let mut first_error = None;
        {
            let mut state = lock(&self.state);
            for Removed { entry, metadata } in std::mem::take(&mut state.removed) {
                let here_again = state.entries.iter().any(|other| match entry.hash() {
                    Some(_) => other.is_torrent(entry.v1.as_deref(), entry.v2.as_deref()),
                    None => other.hash().is_none() && other.name == entry.name,
                });
                if here_again {
                    continue;
                }
                if let (Some(hash), Some(bytes)) = (entry.hash(), &metadata)
                    && let Err(error) = self.store.keep_metadata(hash, bytes)
                {
                    first_error.get_or_insert(DownloadError::Storage {
                        detail: error.to_string(),
                    });
                    continue;
                }
                if let Err(error) = self.store.insert(&entry) {
                    first_error.get_or_insert(error);
                    continue;
                }
                debug_log::write(
                    Area::Torrents,
                    format_args!("#{} {} put back by Undo", entry.id, shown_name(&entry)),
                );
                let index = state.entries.partition_point(|other| other.id < entry.id);
                state.entries.insert(index, entry);
                restored += 1;
            }
        }
        if restored > 0 {
            self.read_waiting();
            self.notify();
        }
        first_error.map_or(Ok(restored), Err)
    }

    /// Try Again, for a magnet link whose peers didn't answer or whose read failed: its file list is read again.
    pub fn try_again(&self, id: i64) -> Result<(), DownloadError> {
        {
            let mut state = lock(&self.state);
            let entry = find(&mut state.entries, id)?;
            let can_try = entry.state == TorrentState::NeedsAttention
                && entry.link.is_some()
                && entry
                    .problem
                    .as_ref()
                    .is_some_and(TorrentError::can_try_again);
            if !can_try {
                return Err(DownloadError::WrongState);
            }
            entry.state = TorrentState::GettingFileList;
            entry.problem = None;
            self.store.update(entry)?;
            debug_log::write(
                Area::Torrents,
                format_args!("#{id} {} to be read again (Try Again)", shown_name(entry)),
            );
        }
        self.read_waiting();
        self.notify();
        Ok(())
    }

    /// Picks which of a torrent's files its download takes, by their place in its list (`VideoInfo::shared_files`,
    /// from 0). Any place the list doesn't have is ignored.
    pub fn set_shared_files(&self, id: i64, picked: &[u32]) -> Result<(), DownloadError> {
        {
            let mut state = lock(&self.state);
            let entry = find(&mut state.entries, id)?;
            let files = entry
                .files
                .as_mut()
                .filter(|files| files.len() > 1)
                .ok_or(DownloadError::WrongState)?;
            let picked: HashSet<u32> = picked.iter().copied().collect();
            for (index, file) in files.iter_mut().enumerate() {
                file.picked = u32::try_from(index).is_ok_and(|index| picked.contains(&index));
            }
            self.store.update(entry)?;
        }
        self.notify();
        Ok(())
    }

    /// Picks a torrent's folder, or `None` for the one the rules give. One that isn't a full path is inside the
    /// download folder.
    pub fn set_folder(&self, id: i64, folder: Option<String>) -> Result<(), DownloadError> {
        let folder = folder
            .map(|folder| folder.trim().to_owned())
            .filter(|folder| !folder.is_empty())
            .map(|folder| {
                let path = std::path::Path::new(&folder);
                if path.is_absolute() {
                    folder
                } else {
                    let downloads = self.settings.get().downloads.resolved_folder();
                    downloads.join(path).display().to_string()
                }
            });
        {
            let mut state = lock(&self.state);
            let entry = find(&mut state.entries, id)?;
            entry.folder = folder;
            self.store.update(entry)?;
        }
        self.notify();
        Ok(())
    }

    /// Picks the rule that decides first what it sets for a torrent, by its ID, or `None` for the rules as usual.
    pub fn set_rule(&self, id: i64, rule_id: Option<String>) -> Result<(), DownloadError> {
        let rule_id = rule_id
            .map(|rule_id| rule_id.trim().to_owned())
            .filter(|rule_id| !rule_id.is_empty());
        {
            let mut state = lock(&self.state);
            let entry = find(&mut state.entries, id)?;
            entry.rule_id = rule_id;
            self.store.update(entry)?;
        }
        self.notify();
        Ok(())
    }

    /// Adds magnet links, saved together in one go.
    fn insert_magnets(
        &self,
        links: &[String],
        origin: Origin,
    ) -> Result<AddedTorrents, DownloadError> {
        let mut outcome = AddedTorrents::default();
        {
            let mut state = lock(&self.state);
            // Each torrent here, and each added now, by both of its hashes as far as they're known.
            let mut here: Vec<(Option<String>, Option<String>)> = state
                .entries
                .iter()
                .map(|entry| (entry.v1.clone(), entry.v2.clone()))
                .collect();
            let added_at = seconds_since_epoch();
            let how = origin.described();
            let mut new = Vec::new();
            for text in links {
                let Some(magnet) = MagnetLink::parse(text) else {
                    debug_log::write(
                        Area::Torrents,
                        format_args!("{text} {how}, left out: not a magnet link"),
                    );
                    continue;
                };
                let same = |known: &Option<String>, given: &Option<String>| {
                    known.is_some() && known == given
                };
                if here
                    .iter()
                    .any(|(v1, v2)| same(v1, &magnet.v1) || same(v2, &magnet.v2))
                {
                    outcome.already_here += 1;
                    debug_log::write(
                        Area::Torrents,
                        format_args!("{} {how}, left out: here already", magnet.key()),
                    );
                    continue;
                }
                here.push((magnet.v1.clone(), magnet.v2.clone()));
                new.push(Entry {
                    id: 0,
                    v1: magnet.v1,
                    v2: magnet.v2,
                    link: Some(text.trim().to_owned()),
                    name: magnet.name.unwrap_or_default(),
                    state: TorrentState::GettingFileList,
                    problem: None,
                    files: None,
                    private: false,
                    folder: None,
                    rule_id: None,
                    added_at,
                    origin,
                });
            }
            self.store.insert_all(&mut new)?;
            outcome.added = u32::try_from(new.len()).unwrap_or(u32::MAX);
            for entry in &new {
                debug_log::write(
                    Area::Torrents,
                    format_args!(
                        "#{} {} {how}",
                        entry.id,
                        entry.link.as_deref().unwrap_or_default()
                    ),
                );
            }
            state.entries.append(&mut new);
        }
        if outcome.added > 0 {
            self.read_waiting();
            self.notify();
        }
        Ok(outcome)
    }

    /// Starts reading the file lists waiting, each on a thread of its own, `READS_AT_ONCE` at most: each thread goes
    /// on with the next one waiting, and ends when none is left, so no thread waits while nothing is read.
    fn read_waiting(&self) {
        let mut started = false;
        {
            let mut state = lock(&self.state);
            while state.readers < READS_AT_ONCE {
                let Some(turn) = claim(&mut state) else {
                    break;
                };
                let me = self.me.clone();
                let id = turn.id;
                let spawned = thread::Builder::new()
                    .name("torrent-reader".to_owned())
                    .spawn(move || read_turns(&me, turn));
                if spawned.is_err() {
                    state.reading.remove(&id);
                    break;
                }
                state.readers += 1;
                started = true;
            }
        }
        if started {
            self.notify();
        }
    }

    /// Reads a magnet link's file list and keeps what was found: the files, all ticked, and the torrent's metadata. A
    /// read that fails or finds no peer in time needs attention. Whether its thread goes on with the next one: not
    /// once the engine stopped for the app closing.
    fn read(&self, turn: &Turn) -> bool {
        debug_log::write(
            Area::Torrents,
            format_args!("#{} asking peers for its file list", turn.id),
        );
        let outcome = self.engine.read_magnet(&turn.link, READ_WAIT, &turn.cancel);
        match &outcome {
            Ok(contents) => debug_log::write(
                Area::Torrents,
                format_args!(
                    "#{} read: {}, {} files, {} bytes",
                    turn.id,
                    contents.name,
                    contents.files.len(),
                    contents.bytes()
                ),
            ),
            Err(error) => debug_log::write(
                Area::Torrents,
                format_args!("#{} couldn't read its file list: {error}", turn.id),
            ),
        }
        let mut announce = None;
        {
            let mut state = lock(&self.state);
            if state
                .reading
                .get(&turn.id)
                .is_some_and(|reading| reading.cancel.is_same(&turn.cancel))
            {
                state.reading.remove(&turn.id);
            }
            // Removed while it was read: Remove has dealt with it.
            if turn.cancel.is_cancelled() {
                return true;
            }
            // Stopped without being removed: the app is closing, and it's read again the next time.
            if outcome == Err(TorrentError::Cancelled) {
                return false;
            }
            // Two magnet links naming a hybrid torrent's two hashes, one each: the same torrent twice. One read
            // already stays, and this one leaves; otherwise this one stays, and the others leave, their reads stopped.
            if let Ok(contents) = &outcome {
                let same: Vec<(i64, bool)> = state
                    .entries
                    .iter()
                    .filter(|other| {
                        other.id != turn.id
                            && other.is_torrent(contents.v1.as_deref(), contents.v2.as_deref())
                    })
                    .map(|other| (other.id, other.files.is_some()))
                    .collect();
                let leaving: Vec<i64> = if let Some((read, _)) = same.iter().find(|(_, read)| *read)
                {
                    debug_log::write(
                        Area::Torrents,
                        format_args!("#{} leaves: #{read} is the same torrent", turn.id),
                    );
                    vec![turn.id]
                } else {
                    for (other, _) in &same {
                        debug_log::write(
                            Area::Torrents,
                            format_args!("#{other} leaves: #{} is the same torrent", turn.id),
                        );
                        if let Some(reading) = state.reading.get(other) {
                            reading.cancel.cancel();
                        }
                    }
                    same.iter().map(|(other, _)| *other).collect()
                };
                for id in &leaving {
                    let _ = self.store.delete(*id);
                }
                state.entries.retain(|entry| !leaving.contains(&entry.id));
                if leaving.contains(&turn.id) {
                    drop(state);
                    self.notify();
                    return true;
                }
            }
            let Some(entry) = state.entries.iter_mut().find(|entry| entry.id == turn.id) else {
                return true;
            };
            match outcome {
                Ok(contents) => match self.store.keep_metadata(contents.id(), &contents.torrent) {
                    Ok(()) => {
                        // A magnet link may name one of a hybrid torrent's two hashes: it has both now.
                        entry.v1 = contents.v1.clone();
                        entry.v2 = contents.v2.clone();
                        entry.name = contents.name.clone();
                        entry.files = Some(shared_files_of(&contents));
                        entry.private = contents.private;
                        entry.state = TorrentState::Ready;
                        entry.problem = None;
                        if entry.origin == Origin::Copied {
                            announce = Some(entry.clone());
                        }
                    }
                    Err(error) => {
                        entry.state = TorrentState::NeedsAttention;
                        entry.problem = Some(TorrentError::Engine {
                            detail: format!("couldn't keep its file list: {error}"),
                        });
                    }
                },
                Err(problem) => {
                    entry.state = TorrentState::NeedsAttention;
                    entry.problem = Some(problem);
                }
            }
            let _ = self.store.update(entry);
        }
        self.notify();
        if let Some(entry) = announce {
            self.listener.copied_magnet_read(&self.present(entry, None));
        }
        true
    }

    fn present(&self, entry: Entry, reading_since: Option<i64>) -> Torrent {
        let video = video_of(&entry);
        let destination = video
            .as_ref()
            .map(|video| self.destination(video, entry.rule_id.as_deref()));
        Torrent {
            id: entry.id,
            info_hash: entry.hash().map(str::to_owned),
            v1_hash: entry.v1,
            v2_hash: entry.v2,
            link: entry.link,
            name: Some(entry.name).filter(|name| !name.is_empty()),
            state: entry.state,
            problem: entry.problem,
            reading_since,
            video,
            destination,
            folder: entry.folder,
            rule_id: entry.rule_id,
            added_at: entry.added_at,
            copied: entry.origin == Origin::Copied,
        }
    }

    /// Where the rules send a torrent, as they would a shared folder's files: the rule `picked` for it first.
    fn destination(&self, video: &VideoInfo, picked: Option<&str>) -> Destination {
        let settings = self.settings.get();
        rules::destination(
            &settings.rules.list,
            &RuleSubject {
                video,
                preset: None,
            },
            picked,
            &settings.downloads.resolved_folder(),
        )
    }

    /// Tells the listener the torrents changed: at once when the last notice went out a while ago, else once that's
    /// up, with the list as it is then.
    fn notify(&self) {
        if self.notices.send_now(CHANGE_GAP) {
            self.send_changes();
        }
    }

    fn send_changes(&self) {
        let torrents = self.list();
        self.listener.changed(&torrents);
    }
}

/// Reads file lists on a thread of its own, from `first` on, while there are some waiting and the list exists.
fn read_turns(torrents: &Weak<Torrents>, first: Turn) {
    let mut turn = first;
    loop {
        let Some(list) = torrents.upgrade() else {
            return;
        };
        let go_on = list.read(&turn);
        let next = {
            let mut state = lock(&list.state);
            let next = go_on.then(|| claim(&mut state)).flatten();
            if next.is_none() {
                state.readers -= 1;
            }
            next
        };
        match next {
            Some(next) => {
                list.notify();
                turn = next;
            }
            None => return,
        }
    }
}

/// The oldest magnet link waiting to have its file list read, marked as being read.
fn claim(state: &mut Contents) -> Option<Turn> {
    let entry = state.entries.iter().find(|entry| {
        entry.state == TorrentState::GettingFileList && !state.reading.contains_key(&entry.id)
    })?;
    let turn = Turn {
        id: entry.id,
        link: entry.link.clone()?,
        cancel: CancelToken::new(),
    };
    state.reading.insert(
        turn.id,
        Reading {
            cancel: turn.cancel.clone(),
            since: milliseconds_since_epoch(),
        },
    );
    Some(turn)
}

/// A torrent's files as a shared folder's, every one ticked.
fn shared_files_of(contents: &TorrentContents) -> Vec<SharedFile> {
    contents
        .files
        .iter()
        .map(|file| SharedFile {
            path: file.path.clone(),
            size: file.size,
            picked: true,
        })
        .collect()
}

/// A torrent read, described as a shared folder is: the site "torrent", its info hash as its ID, its name as its
/// title, and its files, with their ticks when it has several. `None` until its files are known.
fn video_of(entry: &Entry) -> Option<VideoInfo> {
    let files = entry.files.as_ref()?;
    Some(VideoInfo {
        site: SITE.to_owned(),
        site_name: SITE_NAME.to_owned(),
        url: entry
            .link
            .clone()
            .unwrap_or_else(|| magnet_of(entry.v1.as_deref(), entry.v2.as_deref())),
        video_id: entry.hash().unwrap_or_default().to_owned(),
        title: entry.name.clone(),
        uploader: None,
        account: None,
        duration_seconds: None,
        upload_date: None,
        thumbnail_url: None,
        best_height: None,
        post: None,
        files: Some(FileContents {
            count: u32::try_from(files.len()).unwrap_or(u32::MAX),
            bytes: files.iter().map(|file| file.size).sum(),
        }),
        post_files: Vec::new(),
        // A torrent of one file has nothing to pick.
        shared_files: if files.len() > 1 {
            files.clone()
        } else {
            Vec::new()
        },
        playlist: None,
        tags: Vec::new(),
        pixiv: None,
        fanbox: None,
        links: Vec::new(),
    })
}

/// A magnet link to a torrent by its hashes, for one added as a .torrent file: `urn:btih:` for its v1 hash,
/// `urn:btmh:` for its v2 one (a SHA-256 multihash), or both for a hybrid.
fn magnet_of(v1: Option<&str>, v2: Option<&str>) -> String {
    let hashes: Vec<String> = [
        v1.map(|hash| format!("xt=urn:btih:{hash}")),
        v2.map(|hash| format!("xt=urn:btmh:1220{hash}")),
    ]
    .into_iter()
    .flatten()
    .collect();
    format!("magnet:?{}", hashes.join("&"))
}

/// A torrent's name for the debug log: its own, else its info hash, else its link.
fn shown_name(entry: &Entry) -> &str {
    if !entry.name.is_empty() {
        &entry.name
    } else {
        entry.hash().or(entry.link.as_deref()).unwrap_or_default()
    }
}

/// "ready, 3 files, 1234 bytes", for the debug log.
fn described_files(entry: &Entry) -> String {
    let files = entry.files.as_deref().unwrap_or_default();
    format!(
        "ready, {} files, {} bytes",
        files.len(),
        files.iter().map(|file| file.size).sum::<u64>()
    )
}

fn find(entries: &mut [Entry], id: i64) -> Result<&mut Entry, DownloadError> {
    entries
        .iter_mut()
        .find(|entry| entry.id == id)
        .ok_or(DownloadError::NotFound)
}

fn seconds_since_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

fn milliseconds_since_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

#[cfg(test)]
mod tests;
