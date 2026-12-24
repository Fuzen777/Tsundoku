//! Torrents: magnet links and .torrent files, each in the list from the moment it's added until it's removed, apart
//! from the pending links (Pending and Downloads never show one). A torrent is known by its info hash, as the site
//! "torrent" with the hash as its ID: the v1 hash when it has one, else the v2 hash. v1, hybrid and v2-only torrents
//! are all read, and one added again by either of its hashes is the same torrent. A .torrent file holds its file list
//! and is ready at once; a magnet link's is asked of its peers (Getting File List), several links at once on threads of
//! their own, each given 3 minutes before it needs attention as no peers found. Reading asks for the file list only:
//! nothing uploaded, nothing written. The list is kept in `tsundoku.db` and each torrent's metadata in the data folder
//! (`store`), so a torrent's download never asks for it again.
//!
//! Start hands a ready torrent to the engine, as many at a time as Settings → Torrents says, the others waiting in
//! line, each once its drive has room (`downloading`). It writes into a folder apart until its files are complete, then
//! they move into the folder the rules gave it (`moving`), or straight into that folder when Settings → Torrents says.
//! What the engine says of it when it stops, finishes or the app closes, and every minute while it runs, is kept
//! beside its metadata (its resume data), so the next time it goes on from there without its files checked again.
//!
//! Once its files are complete it's recorded in the history at once, and seeds until a stop rule of Settings →
//! Torrents ends it (`seeding`): Finished then.
//!
//! The engine is behind `TorrentEngine` (`engine`): the app answers it with libtorrent (the `tsundoku-libtorrent`
//! crate), tests with a fake. `links` reads magnet links without it.

mod downloading;
mod engine;
mod finishing;
mod folder;
pub mod handlers;
pub mod links;
mod missing;
pub mod moving;
mod network;
mod proxy;
mod relocating;
mod renaming;
mod seeding;
mod store;
pub mod web_links;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Once, Weak};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use ts_rs::TS;

use self::downloading::Live;
pub use self::downloading::{
    FOLLOW_EVERY, RESUME_DATA_EVERY, STALLED_AFTER, TorrentDetails, TorrentFileProgress,
    TorrentHealth, TorrentProgress,
};
pub use self::engine::{
    EnginePhase, EnginePiece, EngineProxy, EngineSettings, EngineStatus, PeerStatus,
    TorrentContents, TorrentEngine, TorrentError, TorrentFile, TorrentJob, TrackerAnswer,
    TrackerStatus,
};
use self::folder::FolderWatch;
pub(crate) use self::folder::is_retryable_recycle_error;
pub use self::folder::{
    LOOK_EVERY as FOLDER_LOOK_EVERY, RecycleBin, SystemRecycleBin, TorrentFolderState,
    TorrentFolderStatus,
};
use self::handlers::Associations;
use self::links::MagnetLink;
pub use self::missing::LOOK_EVERY as MISSING_LOOK_EVERY;
pub use self::network::{
    EngineNetwork, ListenFailure, NetworkStatus, PortForwarding, PortListening, PortMapper,
};
pub use self::seeding::SeedingTarget;
use self::store::TorrentStore;
use self::web_links::FetchLimits;
use crate::cancel::CancelToken;
use crate::change_notices::{self, ChangeNotices};
use crate::database::Database;
use crate::debug_log::{self, Area};
use crate::downloads::{DownloadError, Hold};
use crate::history::{History, PastDownload};
use crate::metadata::{FileContents, SharedFile, VideoInfo};
use crate::passwords::{KnownPasswords, Password};
use crate::pause::Paused;
use crate::pending::files::MAX_FILE_BYTES;
use crate::room::DiskSpace;
use crate::rules::{self, Destination, RuleSubject};
use crate::settings::{SettingsStore, TorrentRoot};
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

/// How long recently browser-adopted and OS-opened `.torrent` files stay remembered to deduplicate races between
/// the browser extension and Windows' `Open with Tsundoku`.
pub const RECENT_ADOPT_WINDOW: Duration = Duration::from_secs(10);

/// Result of adding a browser-adopted `.torrent` file, including whether an `Already in Torrents` notification
/// should be suppressed because Windows already opened the same file moments earlier.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AdoptedBrowserTorrent {
    pub added: AddedTorrents,
    pub suppress_already_here: bool,
}

struct RecentTorrentEvent {
    v1: Option<String>,
    v2: Option<String>,
    path: Option<String>,
    at: Instant,
}

impl RecentTorrentEvent {
    fn matches_path(&self, normalized: &str) -> bool {
        self.path.as_deref() == Some(normalized)
    }

    fn matches_hashes(&self, v1: Option<&str>, v2: Option<&str>) -> bool {
        (v1.is_some() && self.v1.as_deref() == v1) || (v2.is_some() && self.v2.as_deref() == v2)
    }
}

enum RecentRecording {
    BrowserAdopt { path: String, at: Instant },
    OpenedFile { path: String, at: Instant },
}

fn prune_recent(list: &mut Vec<RecentTorrentEvent>, now: Instant) {
    list.retain(|item| now.saturating_duration_since(item.at) < RECENT_ADOPT_WINDOW);
}

/// How long the torrents-changed notices wait after one before sending the next.
const CHANGE_GAP: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum TorrentState {
    /// A magnet link whose file list is asked of its peers, or waits its turn to be (`Torrent::reading_since`).
    GettingFileList,
    /// Its files are known, and it hasn't started.
    Ready,
    /// Started, and waiting in line: Settings → Torrents says how many download at once, and one whose drive lacks
    /// room waits for it (`Torrent::hold`).
    Waiting,
    /// The engine checks the files already in its folder before going on.
    Checking,
    /// Downloading, or waiting for peers (`TorrentProgress::stalled` once nothing moved for a minute).
    Downloading,
    /// Every file picked is downloaded, in the folder it downloaded into apart (Settings → Torrents → Unfinished
    /// Torrents), and they move into its own folder (`Torrent::move_to`), out of the engine meanwhile: then it seeds, or
    /// it's Finished. Moving when the app closes, it moves on at the next start.
    Moving,
    /// Stopped by the user, or downloading when the app closed. What it downloaded is kept; Resume goes on.
    Stopped,
    /// Every file picked is downloaded, and it shares them with other peers until a stop rule of Settings → Torrents
    /// ends it, or it's stopped by hand. It doesn't count among the torrents downloading at once. Seeding when the app
    /// closes, it seeds again at the next start.
    Seeding,
    /// Every file picked is downloaded, and it doesn't seed: it never did, its stop rule ended it, or it was stopped by
    /// hand (Resume Seeding then).
    Finished,
    /// Its files were complete, and some are no longer in its folder, or of another size: moved or deleted by hand,
    /// mostly, so it comes just above Finished rather than needing attention (`Torrent::problem` says which). It's out
    /// of the engine, and its files aren't looked at again until Locate Files… finds them, or Restart downloads them
    /// again.
    FilesMissing,
    /// Its files couldn't be read, or its download stopped on an error: `Torrent::problem` says why.
    NeedsAttention,
}

impl TorrentState {
    /// Whether the engine downloads it now: one of the torrents downloading at once, which the close question counts.
    pub fn is_running(self) -> bool {
        matches!(self, Self::Checking | Self::Downloading)
    }

    /// Whether the engine runs it now, downloading or seeding, so the core follows it.
    pub fn runs_in_engine(self) -> bool {
        self.is_running() || self == Self::Seeding
    }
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
    /// The magnet link Copy Magnet Link copies: the one it was added by, else one written of its info hashes, its name
    /// and its trackers (a .torrent file's). `None` without an info hash.
    pub magnet_link: Option<String>,
    /// Its name: the torrent's own once read, else the one its magnet link gives, or the dropped file's. `None` when
    /// there's none yet.
    pub name: Option<String>,
    /// User-supplied custom stem/folder name when renamed, persisted across restarts.
    pub custom_name: Option<String>,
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
    /// Once started: the folder it downloads into, as the rules (or the folder picked) gave it then.
    pub download_folder: Option<String>,
    /// Its trackers: a magnet link's, a .torrent file's.
    pub trackers: Vec<TorrentTracker>,
    /// Once started: how far its download has come, with its speeds and peers while it runs.
    pub progress: Option<TorrentProgress>,
    /// Why it waits in line other than its turn (its drive hasn't room), or for its file list to be read, or doesn't
    /// seed: Pause Everything paused the torrents or seeding (`Hold::Paused`).
    pub hold: Option<Hold>,
    /// In seconds since 1970.
    #[ts(type = "number")]
    pub added_at: i64,
    /// When it finished, in seconds since 1970.
    #[ts(type = "number | null")]
    pub finished_at: Option<i64>,
    /// Its latest download in the history, once its files are known: the Downloaded Before warning.
    pub last_download: Option<PastDownload>,
    /// Start was pressed while its file list was read: it starts once read.
    pub start_when_read: bool,
    /// Finished, and its archives are being unpacked.
    pub unpacking: bool,
    /// Finished, but one of its archives couldn't be unpacked: why (`DownloadError::Unpack`).
    pub unpack_problem: Option<DownloadError>,
    /// Its files changed since it last ran (a file gone, or of another size), so the engine checked them all again
    /// rather than go on from what it had kept: why, in the engine's words. While the app runs.
    pub files_changed: Option<String>,
    /// While it downloads apart, until its files are complete and moved: the folder they move into, as the rules (or the
    /// folder picked) gave it at Start; `download_folder` is where they are until then.
    pub move_to: Option<String>,
    /// While its files move: how many of their bytes are where they go.
    #[ts(type = "number | null")]
    pub moved: Option<u64>,
    /// For a pure-archive torrent whose archives stay in the root Download Folder to seed: where its extracted contents
    /// go or live. `None` for non-extracting or mixed torrents.
    pub extracted_to: Option<String>,
    /// Whether the seeding archive file(s) were automatically removed after seeding reached its limit (or right after
    /// unpacking when seeding is off).
    pub archives_cleaned: bool,
    /// A magnet link copied in another app and caught by the clipboard watcher.
    pub copied: bool,
}

/// One of a torrent's trackers, which Copy Tracker URL and Copy Tracker Name copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TorrentTracker {
    /// Its address, as the magnet link or the .torrent file gives it.
    pub url: String,
    /// Its name: its address's host (`rules::tracker_site`), as `{tracker}` gives it, or the address itself when it
    /// has none.
    pub name: String,
}

impl TorrentTracker {
    fn of(url: &str) -> Self {
        Self {
            url: url.to_owned(),
            name: rules::tracker_site(url).unwrap_or(url).to_owned(),
        }
    }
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

impl AddedTorrents {
    /// Two outcomes of adding torrents, together.
    fn and(self, other: Self) -> Self {
        Self {
            added: self.added + other.added,
            already_here: self.already_here + other.already_here,
        }
    }
}

/// What fetching web links to .torrent files did (`web_links`): the torrents added, and the links that turned out
/// not to be torrents, which go on as the web links they are.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FetchedTorrentLinks {
    pub torrents: AddedTorrents,
    /// The links that weren't torrents, in their order.
    pub links: Vec<String>,
}

/// Told when the torrents change, to pass them on to the UI.
pub trait TorrentListener: Send + Sync {
    fn changed(&self, torrents: &[Torrent]);

    /// How the torrents downloading are coming along, every second while any is.
    fn progress(&self, _progress: &[TorrentProgress]) {}

    /// A magnet link copied in another app had its file list read. The app notifies the user while its window is
    /// hidden.
    fn copied_magnet_read(&self, _torrent: &Torrent) {}
}

/// What the torrents use.
pub struct TorrentServices {
    pub database: Arc<Database>,
    /// The rules and the download folder, which give a torrent its folder, and the engine's port.
    pub settings: Arc<SettingsStore>,
    /// Where a finished torrent is recorded, and what Downloaded Before goes by.
    pub history: Arc<History>,
    pub engine: Arc<dyn TorrentEngine>,
    pub listener: Arc<dyn TorrentListener>,
    /// Where each torrent's metadata is kept: the data folder's `torrents\`.
    pub metadata_folder: PathBuf,
    /// Where the proxy's password is kept, encrypted: the data folder's `accounts\`, never in a backup.
    pub accounts_folder: PathBuf,
    /// What drives have free, for the room check before a torrent starts.
    pub disks: Arc<dyn DiskSpace>,
    /// How often a thread asks the engine how its torrents are (`FOLLOW_EVERY`). `None` in tests, which call `tick`
    /// themselves.
    pub follow_every: Option<Duration>,
    /// How often a thread looks at the folder .torrent files are taken from (`FOLDER_LOOK_EVERY`). `None` in tests,
    /// which call `look_in_folder` themselves.
    pub folder_look_every: Option<Duration>,
    /// How often a thread looks for torrents' missing files (`MISSING_LOOK_EVERY`). `None` in tests, which call
    /// `look_for_missing_files` themselves.
    pub missing_look_every: Option<Duration>,
    /// Where a .torrent file taken from the folder goes once added, when Settings says so.
    pub recycle_bin: Arc<dyn RecycleBin>,
    /// The current user's registry, where opening magnet links and .torrent files with Tsundoku is registered.
    pub associations: Arc<dyn Associations>,
    /// This copy's exe, which that registration names.
    pub exe: PathBuf,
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
    custom_name: Option<String>,
    original_name: Option<String>,
    state: TorrentState,
    problem: Option<TorrentError>,
    /// Once read: every file, with its tick.
    files: Option<Vec<SharedFile>>,
    private: bool,
    folder: Option<String>,
    rule_id: Option<String>,
    added_at: i64,
    origin: Origin,
    /// Its trackers, each once.
    trackers: Vec<String>,
    /// Once started: the folder it downloads into.
    download_folder: Option<String>,
    /// Bytes of the files picked downloaded, as last known.
    done: u64,
    /// Everything it downloaded and uploaded, over all its runs, as last known.
    downloaded: u64,
    uploaded: u64,
    /// While it waits in line: since when, in milliseconds since 1970, which orders the line.
    queued_at: Option<i64>,
    /// In seconds since 1970.
    finished_at: Option<i64>,
    /// Its download in the history, once a finished torrent is recorded there.
    history_id: Option<i64>,
    /// Start was pressed while its file list was read: it starts once read.
    start_when_read: bool,
    /// Shift+Alt+click from the browser skipped Downloaded Before for this session.
    skip_duplicate: bool,
    /// How long it seeded, over all its runs, counted only while it seeds, in milliseconds.
    seeding_ms: u64,
    /// Resume Seeding was pressed once its stop rule's target was behind it: it seeds until stopped by hand.
    seed_past_target: bool,
    /// While it downloads apart: the folder its files move into once complete (`moving`).
    move_to: Option<String>,
    /// While its files move to another folder of its own (Apply a Rule… or Choose Folder… once started): the state it
    /// goes back to once they're there. `None` for a move out of the folder apart once complete.
    moving_then: Option<TorrentState>,
    /// For a pure-archive torrent whose archives stay in the root Download Folder: where extracted contents go/live.
    extracted_to: Option<String>,
    /// Top-level entry names placed under `extracted_to` by unpacking, for moving on folder/rule change.
    extracted_paths: Vec<String>,
    /// Whether unpacking completed without error into `extracted_to`.
    archives_unpacked: bool,
    /// Set when seeding hit its quota (or non-seeding completion happened) with post-seeding cleanup requested.
    cleanup_pending: bool,
    /// Whether the seeding archive files were automatically disposed after seeding/unpacking.
    archives_cleaned: bool,
}

impl Entry {
    /// A torrent just added, with nothing known of it yet.
    fn new(origin: Origin, added_at: i64) -> Self {
        Self {
            id: 0,
            v1: None,
            v2: None,
            link: None,
            name: String::new(),
            custom_name: None,
            original_name: None,
            state: TorrentState::GettingFileList,
            problem: None,
            files: None,
            private: false,
            folder: None,
            rule_id: None,
            added_at,
            origin,
            trackers: Vec::new(),
            download_folder: None,
            done: 0,
            downloaded: 0,
            uploaded: 0,
            queued_at: None,
            finished_at: None,
            history_id: None,
            start_when_read: false,
            skip_duplicate: false,
            seeding_ms: 0,
            seed_past_target: false,
            move_to: None,
            moving_then: None,
            extracted_to: None,
            extracted_paths: Vec::new(),
            archives_unpacked: false,
            cleanup_pending: false,
            archives_cleaned: false,
        }
    }

    /// Its ID: the v1 hash when it's known, else the v2 hash.
    fn hash(&self) -> Option<&str> {
        self.v1.as_deref().or(self.v2.as_deref())
    }

    /// Whether it's the torrent of these hashes, by either of them.
    fn is_torrent(&self, v1: Option<&str>, v2: Option<&str>) -> bool {
        let same = |mine: Option<&str>, theirs: Option<&str>| mine.is_some() && mine == theirs;
        same(self.v1.as_deref(), v1) || same(self.v2.as_deref(), v2)
    }

    /// The size of the files picked: every file of a torrent of one.
    fn wanted_bytes(&self) -> u64 {
        self.files
            .iter()
            .flatten()
            .filter(|file| file.picked)
            .map(|file| file.size)
            .sum()
    }

    /// Adds trackers it hasn't yet, in order.
    fn add_trackers(&mut self, trackers: &[String]) {
        for tracker in trackers {
            if !self.trackers.contains(tracker) {
                self.trackers.push(tracker.clone());
            }
        }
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
    /// A magnet link the clipboard shortcut sent: started once read when Download Right Away says so, as a copied one.
    Sent,
    /// A .torrent file saved in the folder Settings → Torrents names (`folder`): announced and started as a copied
    /// magnet link is.
    Folder,
    /// A magnet link clicked, or a .torrent file opened, that Windows opened with Tsundoku (`handlers`): started once
    /// read when Download Right Away says so, as one the clipboard shortcut sent.
    Opened,
    /// A .torrent file or magnet link handed over by the browser extension (`browser`).
    Browser,
}

impl Origin {
    /// Where a torrent came from, as the debug log says it.
    fn described(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Copied => "copied, caught by the clipboard watcher",
            Self::File => "dropped as a .torrent file",
            Self::Sent => "sent by the clipboard shortcut",
            Self::Folder => "saved in the folder files are taken from",
            Self::Opened => "opened with Tsundoku",
            Self::Browser => "handed over by the browser",
        }
    }
}

/// A file list being read.
struct Reading {
    cancel: CancelToken,
    /// In milliseconds since 1970.
    since: i64,
}

/// A torrent the last Remove took, with its metadata and its resume data, for Undo to put back.
struct Removed {
    entry: Entry,
    metadata: Option<Vec<u8>>,
    resume: Option<Vec<u8>>,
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
    /// The torrents the engine has, running or paused, by ID.
    in_engine: HashSet<i64>,
    /// How each torrent running now is coming along, by ID.
    live: HashMap<i64, Live>,
    /// Why a torrent waiting in line doesn't start yet, by ID: its drive hasn't room.
    holds: HashMap<i64, Hold>,
    /// Whether a thread follows the engine now.
    following: bool,
    /// The torrents being finished (`finishing`), by ID, with what stops it when the app closes.
    finishing: HashMap<i64, CancelToken>,
    /// The finished torrents whose archives are being unpacked.
    unpacking: HashSet<i64>,
    /// The finished torrents whose seeding archives are being removed after seeding/unpacking.
    cleaning: HashMap<i64, CancelToken>,
    /// Why a finished torrent's archive couldn't be unpacked, while the app runs.
    unpack_problems: HashMap<i64, DownloadError>,
    /// Why a torrent's files were checked again when it started (`Torrent::files_changed`), while the app runs.
    files_changed: HashMap<i64, String>,
    /// When each torrent running now last had its resume data kept, by ID.
    resume_kept: HashMap<i64, Instant>,
    /// The torrents whose files move into their folders now (`moving`), by ID.
    moving: HashMap<i64, moving::Mover>,
    /// The torrents Restart is deleting the files of, waiting in line but not started until they're gone.
    restarting: HashSet<i64>,
    /// The files picked that the look for missing files saw in the folder of each torrent still downloading, by ID:
    /// one of them gone later means what it downloaded went.
    present_files: HashMap<i64, HashSet<usize>>,
    /// The app is closing: nothing starts any more.
    closed: bool,
    /// What Pause Everything paused, as settings.json has it (`set_paused`, `set_seeding_paused`): the torrents
    /// downloading and the file lists' reads, or the seeds.
    paused: Paused,
    /// Browser-adopted `.torrent` files seen within `RECENT_ADOPT_WINDOW`, to silently ignore racing OS opens.
    recent_browser_adopts: Vec<RecentTorrentEvent>,
    /// OS-opened `.torrent` files seen within `RECENT_ADOPT_WINDOW`, to suppress duplicate adopt notifications.
    recent_opened_files: Vec<RecentTorrentEvent>,
}

/// A magnet link's turn to have its file list read.
struct Turn {
    id: i64,
    link: String,
    cancel: CancelToken,
}

pub struct Torrents {
    /// Itself, for the threads it starts to read file lists and follow the engine.
    me: Weak<Self>,
    state: Mutex<Contents>,
    store: TorrentStore,
    settings: Arc<SettingsStore>,
    history: Arc<History>,
    /// The passwords tried on a finished torrent's archives.
    passwords: KnownPasswords,
    engine: Arc<dyn TorrentEngine>,
    listener: Arc<dyn TorrentListener>,
    disks: Arc<dyn DiskSpace>,
    follow_every: Option<Duration>,
    /// Gives the engine its settings once, before it's first used.
    configured: Once,
    /// Where the proxy's password is kept, and the password, read once at the start.
    accounts_folder: PathBuf,
    proxy_password: Mutex<Option<Password>>,
    notices: ChangeNotices,
    /// The folder .torrent files are taken from, between looks.
    folder: Mutex<FolderWatch>,
    recycle_bin: Arc<dyn RecycleBin>,
    associations: Arc<dyn Associations>,
    exe: PathBuf,
}

impl Torrents {
    /// Loads the saved torrents, reads the file lists of those not read yet (one being read when the app closed is
    /// read again) and starts those waiting in line. One that was downloading when the app closed comes back stopped.
    pub fn open(services: TorrentServices) -> Result<Arc<Self>, DownloadError> {
        let passwords = KnownPasswords::new(
            Arc::clone(&services.database),
            Arc::clone(&services.settings),
        );
        let store = TorrentStore::new(services.database, services.metadata_folder);
        let mut entries = store.load()?;
        // Finished torrents whose files went were Files Missing (or, before that, a seed needing attention) until
        // 0.2.170: they're left to History now, as one whose files go is from then on.
        entries.retain(|entry| {
            let gone = entry.state == TorrentState::FilesMissing
                || (entry.state == TorrentState::NeedsAttention
                    && matches!(entry.problem, Some(TorrentError::FilesMissing { .. })));
            if gone {
                let _ = store.delete(entry.id);
                if let Some(hash) = entry.hash() {
                    store.forget_metadata(hash);
                    store.forget_resume_data(hash);
                }
            }
            !gone
        });
        // Torrents kept before their trackers were: a .torrent file's are in its kept metadata, a link's in it.
        for entry in entries.iter_mut().filter(|entry| entry.trackers.is_empty()) {
            if let Some(magnet) = entry.link.as_deref().and_then(MagnetLink::parse) {
                entry.add_trackers(&magnet.trackers);
            } else if let Some(contents) = entry
                .hash()
                .and_then(|hash| store.metadata(hash))
                .and_then(|bytes| services.engine.read_file(&bytes).ok())
            {
                entry.add_trackers(&contents.trackers);
            }
        }
        let torrents = Arc::new_cyclic(|me| Self {
            me: me.clone(),
            state: Mutex::new(Contents {
                entries,
                paused: services.settings.get().paused,
                ..Contents::default()
            }),
            store,
            settings: services.settings,
            history: services.history,
            passwords,
            engine: services.engine,
            listener: services.listener,
            disks: services.disks,
            follow_every: services.follow_every,
            configured: Once::new(),
            proxy_password: Mutex::new(proxy::read(&services.accounts_folder)),
            accounts_folder: services.accounts_folder,
            notices: ChangeNotices::default(),
            folder: Mutex::new(FolderWatch::default()),
            recycle_bin: services.recycle_bin,
            associations: services.associations,
            exe: services.exe,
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
        torrents.schedule();
        torrents.seed_again();
        torrents.claim_handlers();
        // One whose files were moving when the app closed.
        torrents.resume_moves();
        // The folder .torrent files are taken from: at once, for those saved while Tsundoku was closed, then now and
        // then.
        if let Some(every) = services.folder_look_every {
            let looking = Arc::downgrade(&torrents);
            let _ = thread::Builder::new()
                .name("torrent-folder".to_owned())
                .spawn(move || {
                    while let Some(torrents) = looking.upgrade() {
                        if lock(&torrents.state).closed {
                            return;
                        }
                        torrents.look_in_folder(Instant::now());
                        drop(torrents);
                        thread::sleep(every);
                    }
                });
        }
        // Files gone while the app was closed, then now and then.
        if let Some(every) = services.missing_look_every {
            let looking = Arc::downgrade(&torrents);
            let _ = thread::Builder::new()
                .name("torrent-missing-files".to_owned())
                .spawn(move || {
                    while let Some(torrents) = looking.upgrade() {
                        if lock(&torrents.state).closed {
                            return;
                        }
                        torrents.look_for_missing_files();
                        drop(torrents);
                        thread::sleep(every);
                    }
                });
        }
        // One that finished as the app closed, before its history entry was made.
        let unrecorded: Vec<i64> = lock(&torrents.state)
            .entries
            .iter()
            .filter(|entry| {
                matches!(entry.state, TorrentState::Finished | TorrentState::Seeding)
                    && entry.history_id.is_none()
            })
            .map(|entry| entry.id)
            .collect();
        for id in unrecorded {
            torrents.spawn_finishing(id);
        }
        // One whose seeding archive was queued for post-seeding cleanup before the app closed.
        let pending_cleanups: Vec<i64> = lock(&torrents.state)
            .entries
            .iter()
            .filter(|entry| {
                entry.state == TorrentState::Finished
                    && entry.extracted_to.is_some()
                    && entry.archives_unpacked
                    && entry.cleanup_pending
                    && !entry.archives_cleaned
            })
            .map(|entry| entry.id)
            .collect();
        for id in pending_cleanups {
            torrents.maybe_spawn_cleanup(id);
        }
        Ok(torrents)
    }

    /// Every torrent, oldest first.
    pub fn list(&self) -> Vec<Torrent> {
        let shown: Vec<Shown> = {
            let state = lock(&self.state);
            state
                .entries
                .iter()
                .map(|entry| Shown {
                    entry: entry.clone(),
                    reading_since: state.reading.get(&entry.id).map(|reading| reading.since),
                    progress: state.live.get(&entry.id).map(|live| live.progress.clone()),
                    hold: paused_hold(&state, entry)
                        .or_else(|| state.holds.get(&entry.id).cloned()),
                    unpacking: state.unpacking.contains(&entry.id),
                    unpack_problem: state.unpack_problems.get(&entry.id).cloned(),
                    files_changed: state.files_changed.get(&entry.id).cloned(),
                    moved: state.moving.get(&entry.id).map(|mover| mover.moved),
                })
                .collect()
        };
        shown.into_iter().map(|shown| self.present(shown)).collect()
    }

    /// Adds magnet links pasted, typed, dropped or sent by the clipboard shortcut, skipping anything that isn't one and
    /// torrents here already. Their file lists are read at once.
    pub fn add_magnets(&self, links: &[String]) -> Result<AddedTorrents, DownloadError> {
        self.insert_magnets(links, Origin::Added, false)
    }

    /// Adds magnet links copied in another app (the clipboard watcher), as `add_magnets` does. Once a file list is
    /// read, the listener hears of it, to tell the user while the window is hidden, and it starts by itself when
    /// Download Right Away says so (a rule's, else Settings').
    pub fn catch(&self, links: &[String]) -> Result<AddedTorrents, DownloadError> {
        self.insert_magnets(links, Origin::Copied, false)
    }

    /// Adds magnet links the clipboard shortcut sent, as `add_magnets` does; each starts by itself once read when
    /// Download Right Away says so, as a copied one does.
    pub fn add_sent(&self, links: &[String]) -> Result<AddedTorrents, DownloadError> {
        self.insert_magnets(links, Origin::Sent, false)
    }

    /// Adds a .torrent file dropped on the window, read from its bytes without the network: ready at once, its
    /// metadata kept. A file that isn't a torrent stays, under its name, to say so.
    pub fn add_file(&self, name: &str, bytes: &[u8]) -> Result<AddedTorrents, DownloadError> {
        self.add_read(
            name,
            self.engine.read_file(bytes),
            Origin::File,
            None,
            false,
        )
    }

    /// Whether `bytes` parses as a valid .torrent within the size limit.
    pub fn is_valid_torrent_file(&self, bytes: &[u8]) -> bool {
        bytes.len() as u64 <= MAX_FILE_BYTES && self.engine.read_file(bytes).is_ok()
    }

    /// Adds a valid .torrent file handed over by the browser directly into Torrents (without adding the .torrent file
    /// itself to Downloads or History). Rejects invalid bytes without creating a placeholder row. With
    /// `skip_duplicate`, skips the History check (Shift+Alt+click).
    pub fn add_browser_file(
        &self,
        name: &str,
        bytes: &[u8],
        skip_duplicate: bool,
    ) -> Result<AddedTorrents, DownloadError> {
        let contents = self
            .engine
            .read_file(bytes)
            .map_err(|error| DownloadError::Torrent { error })?;
        self.add_read(name, Ok(contents), Origin::Browser, None, skip_duplicate)
    }

    /// Adds a valid `.torrent` file adopted from a finished browser download, recording its info hash(es) and
    /// normalized source path in the recent-adopt window so a racing Windows `Open with Tsundoku` is silently ignored,
    /// and suppressing a duplicate `Already in Torrents` notice when Windows beat adoption.
    pub fn add_adopted_browser_file(
        &self,
        name: &str,
        bytes: &[u8],
        source_path: &Path,
        skip_duplicate: bool,
    ) -> Result<AdoptedBrowserTorrent, DownloadError> {
        self.add_adopted_browser_file_at(name, bytes, source_path, skip_duplicate, Instant::now())
    }

    pub(super) fn add_adopted_browser_file_at(
        &self,
        name: &str,
        bytes: &[u8],
        source_path: &Path,
        skip_duplicate: bool,
        at: Instant,
    ) -> Result<AdoptedBrowserTorrent, DownloadError> {
        let contents = self
            .engine
            .read_file(bytes)
            .map_err(|error| DownloadError::Torrent { error })?;
        let path = handlers::normalized_path(source_path);
        let (added, suppress_already_here) = self.add_read_inner(
            name,
            Ok(contents),
            Origin::Browser,
            None,
            skip_duplicate,
            Some(RecentRecording::BrowserAdopt { path, at }),
        )?;
        Ok(AdoptedBrowserTorrent {
            added,
            suppress_already_here,
        })
    }

    pub(super) fn is_recently_adopted_path(&self, norm_path: &str, now: Instant) -> bool {
        let mut state = lock(&self.state);
        prune_recent(&mut state.recent_browser_adopts, now);
        state
            .recent_browser_adopts
            .iter()
            .any(|event| event.matches_path(norm_path))
    }

    pub(super) fn is_recently_adopted_hashes(
        &self,
        v1: Option<&str>,
        v2: Option<&str>,
        now: Instant,
    ) -> bool {
        let mut state = lock(&self.state);
        prune_recent(&mut state.recent_browser_adopts, now);
        state
            .recent_browser_adopts
            .iter()
            .any(|event| event.matches_hashes(v1, v2))
    }

    /// Adds a magnet link handed over by the browser directly into Torrents.
    pub fn add_browser_magnet(
        &self,
        link: &str,
        skip_duplicate: bool,
    ) -> Result<AddedTorrents, DownloadError> {
        self.insert_magnets(
            std::slice::from_ref(&link.to_owned()),
            Origin::Browser,
            skip_duplicate,
        )
    }

    /// Adds magnet links sent from the browser extension (`Send Link` / `Send Page`) using `Origin::Browser` so
    /// Tsundoku announces them once read without duplicating an extension toast.
    pub fn add_browser_magnets(&self, links: &[String]) -> Result<AddedTorrents, DownloadError> {
        self.insert_magnets(links, Origin::Browser, false)
    }

    /// Fetches web links to `.torrent` files sent from the browser extension using `Origin::Browser`.
    pub fn add_browser_web_links(
        &self,
        links: &[String],
    ) -> Result<FetchedTorrentLinks, DownloadError> {
        self.fetch_and_add(links, Origin::Browser, FetchLimits::default())
    }

    /// Fetches web links to .torrent files pasted, typed or dropped in the window (`web_links`): each that's a
    /// torrent is added as a dropped .torrent file is, and the others are answered, to go on as the web links they
    /// are.
    pub fn add_web_links(&self, links: &[String]) -> Result<FetchedTorrentLinks, DownloadError> {
        self.fetch_and_add(links, Origin::File, FetchLimits::default())
    }

    /// Fetches web links to .torrent files copied in another app (the clipboard watcher), as `add_web_links` does;
    /// each torrent is then announced and started as a copied magnet link is once read.
    pub fn catch_web_links(&self, links: &[String]) -> Result<FetchedTorrentLinks, DownloadError> {
        self.fetch_and_add(links, Origin::Copied, FetchLimits::default())
    }

    /// Fetches web links to .torrent files sent from outside the window (the clipboard shortcut, a page a browser
    /// sent), as `add_web_links` does; each torrent then starts as a magnet link the shortcut sent does.
    pub fn add_sent_web_links(
        &self,
        links: &[String],
    ) -> Result<FetchedTorrentLinks, DownloadError> {
        self.fetch_and_add(links, Origin::Sent, FetchLimits::default())
    }

    /// Fetches each link in turn, adding those that are torrents; a link that answers anything else, or nothing in
    /// time, goes on as a web link.
    fn fetch_and_add(
        &self,
        links: &[String],
        origin: Origin,
        limits: FetchLimits,
    ) -> Result<FetchedTorrentLinks, DownloadError> {
        let mut fetched = FetchedTorrentLinks::default();
        for link in links {
            let read = web_links::fetch(link, limits)
                .map_err(|why| why.to_string())
                .and_then(|file| match self.engine.read_file(&file.bytes) {
                    Ok(contents) => Ok((file.name, contents)),
                    Err(problem) => Err(format!("not a torrent: {problem}")),
                });
            match read {
                Ok((name, contents)) => {
                    let added = self.add_read(&name, Ok(contents), origin, Some(link), false)?;
                    fetched.torrents = fetched.torrents.and(added);
                }
                Err(why) => {
                    debug_log::write(
                        Area::Torrents,
                        format_args!(
                            "{link} {}, goes on as a web link: {why}",
                            origin.described()
                        ),
                    );
                    fetched.links.push(link.clone());
                }
            }
        }
        Ok(fetched)
    }

    /// Adds a .torrent file read (or not) from its bytes: ready at once, its metadata kept, then started and announced
    /// as a magnet link from the same place is once read. A file that isn't a torrent stays, under its name, to say
    /// so. `from` is the web link it was fetched from, for the debug log.
    fn add_read(
        &self,
        name: &str,
        read: Result<TorrentContents, TorrentError>,
        origin: Origin,
        from: Option<&str>,
        skip_duplicate: bool,
    ) -> Result<AddedTorrents, DownloadError> {
        self.add_read_inner(name, read, origin, from, skip_duplicate, None)
            .map(|(added, _)| added)
    }

    fn add_read_inner(
        &self,
        name: &str,
        read: Result<TorrentContents, TorrentError>,
        origin: Origin,
        from: Option<&str>,
        skip_duplicate: bool,
        recent: Option<RecentRecording>,
    ) -> Result<(AddedTorrents, bool), DownloadError> {
        let how = match from {
            Some(link) => format!("fetched from {link}, {}", origin.described()),
            None => origin.described().to_owned(),
        };
        let id;
        let mut announce = None;
        let mut start_now = false;
        let mut suppress_already_here = false;
        {
            let mut state = lock(&self.state);
            let mut entry = Entry::new(origin, seconds_since_epoch());
            entry.skip_duplicate = skip_duplicate;
            match read {
                Ok(contents) => {
                    if let Some(RecentRecording::BrowserAdopt { path, at }) = &recent {
                        prune_recent(&mut state.recent_opened_files, *at);
                        suppress_already_here = state.recent_opened_files.iter().any(|event| {
                            event.matches_path(path)
                                && event
                                    .matches_hashes(contents.v1.as_deref(), contents.v2.as_deref())
                        });
                    }
                    if state.entries.iter().any(|entry| {
                        entry.is_torrent(contents.v1.as_deref(), contents.v2.as_deref())
                    }) {
                        if let Some(RecentRecording::BrowserAdopt { path, at }) = recent {
                            prune_recent(&mut state.recent_browser_adopts, at);
                            state.recent_browser_adopts.push(RecentTorrentEvent {
                                v1: contents.v1.clone(),
                                v2: contents.v2.clone(),
                                path: Some(path),
                                at,
                            });
                        }
                        debug_log::write(
                            Area::Torrents,
                            format_args!(
                                "{name} {how}, left out: {} is here already",
                                contents.id()
                            ),
                        );
                        return Ok((
                            AddedTorrents {
                                added: 0,
                                already_here: 1,
                            },
                            suppress_already_here,
                        ));
                    }
                    self.store
                        .keep_metadata(contents.id(), &contents.torrent)
                        .map_err(|error| DownloadError::Storage {
                            detail: error.to_string(),
                        })?;
                    entry.files = Some(shared_files_of(&contents));
                    entry.add_trackers(&contents.trackers);
                    entry.v1 = contents.v1;
                    entry.v2 = contents.v2;
                    entry.name = contents.name;
                    entry.state = TorrentState::Ready;
                    entry.private = contents.private;
                    self.tick_left_out(&mut entry);
                    if self.starts_once_read(&entry) {
                        if self.root_not_chosen() {
                            entry.start_when_read = true;
                        } else {
                            start_now = true;
                        }
                    }
                    if matches!(
                        origin,
                        Origin::Copied | Origin::Folder | Origin::Browser | Origin::Opened
                    ) {
                        announce = Some(entry.clone());
                    }
                }
                Err(problem) => {
                    if state
                        .entries
                        .iter()
                        .any(|entry| entry.hash().is_none() && entry.name == name)
                    {
                        return Ok((
                            AddedTorrents {
                                added: 0,
                                already_here: 1,
                            },
                            false,
                        ));
                    }
                    entry.name = name.to_owned();
                    entry.state = TorrentState::NeedsAttention;
                    entry.problem = Some(problem);
                }
            }
            match self.store.insert(&entry) {
                Ok(new_id) => entry.id = new_id,
                Err(error) => {
                    if let Some(hash) = entry.hash() {
                        self.store.forget_metadata(hash);
                    }
                    return Err(error);
                }
            }
            match recent {
                Some(RecentRecording::BrowserAdopt { path, at }) => {
                    prune_recent(&mut state.recent_browser_adopts, at);
                    state.recent_browser_adopts.push(RecentTorrentEvent {
                        v1: entry.v1.clone(),
                        v2: entry.v2.clone(),
                        path: Some(path),
                        at,
                    });
                }
                Some(RecentRecording::OpenedFile { path, at }) => {
                    prune_recent(&mut state.recent_opened_files, at);
                    state.recent_opened_files.push(RecentTorrentEvent {
                        v1: entry.v1.clone(),
                        v2: entry.v2.clone(),
                        path: Some(path),
                        at,
                    });
                }
                None => {}
            }
            id = entry.id;
            if let Some(announced) = announce.as_mut() {
                announced.id = id;
            }
            debug_log::write(
                Area::Torrents,
                format_args!(
                    "#{id} {name} {how}: {}",
                    match &entry.problem {
                        Some(problem) => format!("needs attention, {problem}"),
                        None => described_files(&entry),
                    }
                ),
            );
            state.entries.push(entry);
        }
        self.notify();
        if start_now && let Err(error) = self.start(id) {
            debug_log::write(
                Area::Torrents,
                format_args!("#{id} couldn't start once added: {error}"),
            );
        }
        if let Some(entry) = announce {
            self.announce(entry);
        }
        Ok((
            AddedTorrents {
                added: 1,
                already_here: 0,
            },
            false,
        ))
    }

    /// Removes torrents, stopping the reads of their file lists and their downloads, and deleting their metadata.
    /// With `delete_files`, what each downloaded is deleted too (the call returns once it is), and Undo can't put them
    /// back; without, their files stay where they are and they're kept until the next removal, so Undo can
    /// (`restore_removed`). How many were removed.
    pub fn remove(&self, ids: &[i64], delete_files: bool) -> Result<usize, DownloadError> {
        let count;
        let mut deletions = Vec::new();
        // Those the engine has, which leave it once what it says of them is kept for Undo.
        let mut leaving = Vec::new();
        {
            let mut state = lock(&self.state);
            for id in ids {
                if let Some(reading) = state.reading.get(id) {
                    reading.cancel.cancel();
                }
                // Its files stop moving between two of them: some may be in its folder already.
                if let Some(mover) = state.moving.remove(id) {
                    mover.cancel();
                }
                if let Some(cleaning) = state.cleaning.remove(id) {
                    cleaning.cancel();
                }
                let Some(entry) = state.entries.iter().find(|entry| entry.id == *id) else {
                    continue;
                };
                let in_engine = state.in_engine.contains(id);
                if delete_files {
                    if in_engine {
                        deletions.push(Deletion::InEngine(*id));
                    } else if entry.download_folder.is_some()
                        && !entry.archives_cleaned
                        && let Ok(job) = self.job_for(entry)
                    {
                        // Moving, or stopped partway: those already in its own folder too.
                        if let Some(folder) = &entry.move_to {
                            deletions.push(Deletion::Left(TorrentJob {
                                folder: PathBuf::from(folder),
                                ..job.clone()
                            }));
                        }
                        deletions.push(Deletion::Left(job));
                    }
                } else if in_engine {
                    // Paused now, so nothing changes before its resume data is asked for.
                    self.engine.pause(*id);
                    leaving.push(*id);
                }
                state.in_engine.remove(id);
                state.live.remove(id);
                state.holds.remove(id);
                state.unpack_problems.remove(id);
                state.files_changed.remove(id);
                state.resume_kept.remove(id);
                self.store.delete(*id)?;
            }
            let (removed, kept): (Vec<Entry>, Vec<Entry>) = std::mem::take(&mut state.entries)
                .into_iter()
                .partition(|entry| ids.contains(&entry.id));
            state.entries = kept;
            let removed: Vec<Removed> = removed
                .into_iter()
                .map(|entry| {
                    let (metadata, resume) = match entry.hash() {
                        Some(hash) => {
                            let kept = (self.store.metadata(hash), self.store.resume_data(hash));
                            self.store.forget_metadata(hash);
                            self.store.forget_resume_data(hash);
                            kept
                        }
                        None => (None, None),
                    };
                    debug_log::write(
                        Area::Torrents,
                        format_args!(
                            "#{} {} removed{}",
                            entry.id,
                            shown_name(&entry),
                            if delete_files { " with its files" } else { "" }
                        ),
                    );
                    Removed {
                        entry,
                        metadata,
                        resume,
                    }
                })
                .collect();
            count = removed.len();
            state.removed = if delete_files { Vec::new() } else { removed };
        }
        // Outside the lock, as the engine waits for its answers: what it says of those leaving it, so Undo puts each
        // back where it was, then they leave.
        if !leaving.is_empty() {
            let answers = self.engine.resume_data(&leaving, false);
            for id in &leaving {
                let _ = self.engine.remove(*id, false);
            }
            let mut state = lock(&self.state);
            for (id, bytes) in answers {
                if let Some(removed) = state
                    .removed
                    .iter_mut()
                    .find(|removed| removed.entry.id == id)
                {
                    removed.resume = Some(bytes);
                }
            }
        }
        // Outside the lock: deleting waits until the files are gone.
        let mut first_error = None;
        for deletion in deletions {
            let deleted = match &deletion {
                Deletion::InEngine(id) => self.engine.remove(*id, true),
                Deletion::Left(job) => self.engine.delete_files(job),
            };
            if let Err(error) = deleted {
                debug_log::write(
                    Area::Torrents,
                    format_args!("couldn't delete a removed torrent's files: {error}"),
                );
                first_error.get_or_insert(DownloadError::Torrent {
                    error: TorrentError::FilesNotDeleted {
                        detail: error.to_string(),
                    },
                });
            }
        }
        self.notify();
        self.schedule();
        first_error.map_or(Ok(count), Err)
    }

    /// Takes finished torrents whose files are gone out of the list, quietly: their History entries stay (shown missing
    /// there, where Locate Files… finds them again), as a cleared finished download's does. They leave the engine if a
    /// seed was in it, with their kept metadata and resume data; nothing on the disk is touched, and the last removal's
    /// Undo is left as it was.
    pub(super) fn leave_for_history(&self, ids: &[i64]) {
        if ids.is_empty() {
            return;
        }
        let mut leaving = Vec::new();
        {
            let mut state = lock(&self.state);
            for id in ids {
                if let Some(cleaning) = state.cleaning.remove(id) {
                    cleaning.cancel();
                }
                if state.in_engine.remove(id) {
                    leaving.push(*id);
                }
                state.live.remove(id);
                state.holds.remove(id);
                state.unpack_problems.remove(id);
                state.files_changed.remove(id);
                state.resume_kept.remove(id);
                state.present_files.remove(id);
            }
            let (gone, kept): (Vec<Entry>, Vec<Entry>) = std::mem::take(&mut state.entries)
                .into_iter()
                .partition(|entry| ids.contains(&entry.id));
            state.entries = kept;
            for entry in gone {
                let _ = self.store.delete(entry.id);
                if let Some(hash) = entry.hash() {
                    self.store.forget_metadata(hash);
                    self.store.forget_resume_data(hash);
                }
                debug_log::write(
                    Area::Torrents,
                    format_args!(
                        "#{} {}: its files are gone, so it left Torrents; its History entry stays",
                        entry.id,
                        shown_name(&entry)
                    ),
                );
            }
        }
        for id in leaving {
            let _ = self.engine.remove(id, false);
        }
        self.notify();
        self.schedule();
    }

    /// Undo for the last removal: puts its torrents back as they were, with their IDs and metadata, so they take their
    /// places again. One whose file list was being read is read again; one that was downloading or waiting comes back
    /// stopped; one here again by now stays out. How many came back; the first error is returned once every other one
    /// is back.
    pub fn restore_removed(&self) -> Result<usize, DownloadError> {
        let mut restored = 0;
        let mut first_error = None;
        {
            let mut state = lock(&self.state);
            for Removed {
                mut entry,
                metadata,
                resume,
            } in std::mem::take(&mut state.removed)
            {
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
                // Without it, its files are only checked again.
                if let (Some(hash), Some(bytes)) = (entry.hash(), &resume) {
                    let _ = self.store.keep_resume_data(hash, bytes);
                }
                if entry.state.is_running() || entry.state == TorrentState::Waiting {
                    entry.state = TorrentState::Stopped;
                    entry.queued_at = None;
                }
                // Removed while it seeded: it stopped seeding, as Remove does.
                if entry.state == TorrentState::Seeding {
                    entry.state = TorrentState::Finished;
                    entry.seed_past_target = false;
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
            // One whose files were moving moves on, those already moved left where they are.
            self.resume_moves();
            self.notify();
        }
        first_error.map_or(Ok(restored), Err)
    }

    /// Try Again, for a magnet link whose peers didn't answer or whose read failed (its file list is read again), for
    /// a download that stopped on an error or a tracker's refusal (it goes back in line, and on from where it was), or
    /// for a torrent whose files went missing (Files Missing: it seeds, its files checked first, which puts it back if
    /// they're back), for one some of whose download went (it goes back in line, its files checked), or for one whose
    /// files couldn't move into its folder (they move again).
    pub fn try_again(&self, id: i64) -> Result<(), DownloadError> {
        self.try_again_one(id, true)
    }

    /// Retries every eligible failed/missing torrent in `ids`, skipping entries in another state and notifying once at the end.
    pub fn try_again_many(&self, ids: &[i64]) -> Result<usize, DownloadError> {
        let mut updated = 0usize;
        for id in unique_ids(ids) {
            match self.try_again_one(id, false) {
                Ok(()) => updated += 1,
                Err(DownloadError::WrongState | DownloadError::NotFound) => {}
                Err(error) => {
                    if updated > 0 {
                        self.schedule();
                        self.read_waiting();
                        self.follow();
                        self.notify();
                    }
                    return Err(error);
                }
            }
        }
        if updated > 0 {
            self.schedule();
            self.read_waiting();
            self.follow();
            self.notify();
        }
        Ok(updated)
    }

    fn try_again_one(&self, id: i64, finish: bool) -> Result<(), DownloadError> {
        let (state, problem) = lock(&self.state)
            .entries
            .iter()
            .find(|entry| {
                entry.id == id
                    && matches!(
                        entry.state,
                        TorrentState::NeedsAttention | TorrentState::FilesMissing
                    )
            })
            .map(|entry| (entry.state, entry.problem.clone()))
            .unwrap_or((TorrentState::NeedsAttention, None));
        match problem {
            Some(TorrentError::FilesMissing { .. }) => return self.seed_one(id, state, finish),
            Some(TorrentError::MoveFailed { .. }) => return self.move_again(id),
            _ => {}
        }
        let started;
        {
            let mut state = lock(&self.state);
            let entry = find(&mut state.entries, id)?;
            let can_try = entry.state == TorrentState::NeedsAttention
                && entry
                    .problem
                    .as_ref()
                    .is_some_and(TorrentError::can_try_again);
            started = entry.download_folder.is_some();
            if !can_try || !(started || entry.link.is_some()) {
                return Err(DownloadError::WrongState);
            }
            entry.problem = None;
            if started {
                entry.state = TorrentState::Waiting;
                entry.queued_at = Some(milliseconds_since_epoch());
            } else {
                entry.state = TorrentState::GettingFileList;
            }
            self.store.update(entry)?;
            debug_log::write(
                Area::Torrents,
                format_args!(
                    "#{id} {} to be {} again (Try Again)",
                    shown_name(entry),
                    if started { "downloaded" } else { "read" }
                ),
            );
        }
        if finish {
            if started {
                self.schedule();
            } else {
                self.read_waiting();
            }
            self.notify();
        }
        Ok(())
    }

    /// Picks which of a torrent's files its download takes, by their place in its list (`VideoInfo::shared_files`,
    /// from 0). Any place the list doesn't have is ignored. Only before it starts.
    pub fn set_shared_files(&self, id: i64, picked: &[u32]) -> Result<(), DownloadError> {
        {
            let mut state = lock(&self.state);
            let entry = find(&mut state.entries, id)?;
            if entry.download_folder.is_some() {
                return Err(DownloadError::WrongState);
            }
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
    /// torrents' root folder (Settings → Torrents → Torrent Folder). Before it starts, only saved; once started, its files move there (`relocating`).
    pub fn set_folder(&self, id: i64, folder: Option<String>) -> Result<(), DownloadError> {
        let folder = self.normalize_folder(folder);
        self.change_placement(id, |entry| entry.folder = folder)
    }

    /// Picks a folder across multiple torrents atomically, skipping missing or non-movable entries.
    pub fn set_folders(&self, ids: &[i64], folder: Option<String>) -> Result<usize, DownloadError> {
        let folder = self.normalize_folder(folder);
        self.change_placements(ids, |entry| entry.folder.clone_from(&folder))
    }

    /// Picks the rule that decides first what it sets for a torrent, by its ID, or `None` for the rules as usual.
    /// Before it starts, only saved; once started, its files move to the folder the rules then give it, unless a
    /// folder was picked for it (`relocating`).
    pub fn set_rule(&self, id: i64, rule_id: Option<String>) -> Result<(), DownloadError> {
        let rule_id = normalize_rule_id(rule_id);
        self.change_placement(id, |entry| entry.rule_id = rule_id)
    }

    /// Picks a rule across multiple torrents atomically, skipping missing or non-movable entries.
    pub fn set_rules(&self, ids: &[i64], rule_id: Option<String>) -> Result<usize, DownloadError> {
        let rule_id = normalize_rule_id(rule_id);
        self.change_placements(ids, |entry| entry.rule_id.clone_from(&rule_id))
    }

    fn normalize_folder(&self, folder: Option<String>) -> Option<String> {
        folder
            .map(|folder| folder.trim().to_owned())
            .filter(|folder| !folder.is_empty())
            .map(|folder| {
                let path = std::path::Path::new(&folder);
                if path.is_absolute() {
                    folder
                } else {
                    self.torrent_root(None, None)
                        .join(path)
                        .display()
                        .to_string()
                }
            })
    }

    /// Adds magnet links, saved together in one go.
    fn insert_magnets(
        &self,
        links: &[String],
        origin: Origin,
        skip_duplicate: bool,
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
                let mut entry = Entry::new(origin, added_at);
                entry.skip_duplicate = skip_duplicate;
                entry.add_trackers(&magnet.trackers);
                entry.v1 = magnet.v1;
                entry.v2 = magnet.v2;
                entry.link = Some(text.trim().to_owned());
                entry.name = magnet.name.unwrap_or_default();
                new.push(entry);
            }
            self.store.insert_all(&mut new)?;
            outcome.added = u32::try_from(new.len()).unwrap_or(u32::MAX);
            for entry in &new {
                let target = if origin == Origin::Browser {
                    entry.hash().unwrap_or("magnet")
                } else {
                    entry.link.as_deref().unwrap_or_default()
                };
                debug_log::write(
                    Area::Torrents,
                    format_args!("#{} {} {how}", entry.id, target),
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
            while state.readers < READS_AT_ONCE && !state.closed {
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
        let started = Instant::now();
        debug_log::write(
            Area::Torrents,
            format_args!("#{} asking peers for its file list", turn.id),
        );
        self.prepare_engine();
        let mut outcome = self.engine.read_magnet(&turn.link, READ_WAIT, &turn.cancel);
        // Without the DHT, only its trackers and the home network could answer: the error says so.
        if let Err(TorrentError::NoPeers { without_dht, .. }) = &mut outcome {
            *without_dht = !self.dht_on();
        }
        let elapsed = debug_log::format_elapsed(started.elapsed());
        match &outcome {
            Ok(contents) => debug_log::write(
                Area::Torrents,
                format_args!(
                    "#{} read in {elapsed}: {}, {} files, {} bytes",
                    turn.id,
                    contents.name,
                    contents.files.len(),
                    contents.bytes()
                ),
            ),
            Err(error) => debug_log::write(
                Area::Torrents,
                format_args!(
                    "#{} couldn't read its file list after {elapsed}: {error}",
                    turn.id
                ),
            ),
        }
        let mut announce = None;
        let mut start_now = false;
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
            if turn.cancel.is_cancelled() && !state.closed {
                return true;
            }
            // Stopped without being removed: the app is closing, and it's read again the next time.
            if outcome == Err(TorrentError::Cancelled) || state.closed {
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
                        entry.add_trackers(&contents.trackers);
                        entry.state = TorrentState::Ready;
                        entry.problem = None;
                        self.tick_left_out(entry);
                        if matches!(
                            entry.origin,
                            Origin::Copied | Origin::Browser | Origin::Opened
                        ) {
                            announce = Some(entry.clone());
                        }
                        if self.starts_once_read(entry) {
                            if self.root_not_chosen() {
                                entry.start_when_read = true;
                            } else {
                                start_now = true;
                            }
                        } else {
                            // Start pressed meanwhile is spent: one the history has waits for Download Again.
                            entry.start_when_read = false;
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
        if start_now && let Err(error) = self.start(turn.id) {
            debug_log::write(
                Area::Torrents,
                format_args!("#{} couldn't start once read: {error}", turn.id),
            );
        }
        if let Some(entry) = announce {
            self.announce(entry);
        }
        true
    }

    /// Tells the listener a torrent copied in another app, or saved in the folder files are taken from, is in the list,
    /// to tell the user while the window is hidden.
    fn announce(&self, entry: Entry) {
        self.listener.copied_magnet_read(&self.present(Shown {
            entry,
            reading_since: None,
            progress: None,
            hold: None,
            unpacking: false,
            unpack_problem: None,
            files_changed: None,
            moved: None,
        }));
    }

    fn present(&self, shown: Shown) -> Torrent {
        let Shown {
            entry,
            reading_since,
            progress,
            hold,
            unpacking,
            unpack_problem,
            files_changed,
            moved,
        } = shown;
        let video = video_of(&entry);
        let last_download = video.as_ref().and_then(|video| {
            self.history
                .last_download(&video.site, &video.video_id)
                .ok()
                .flatten()
        });
        let destination = video
            .as_ref()
            .map(|video| self.destination(video, entry.rule_id.as_deref()));
        let progress = progress.or_else(|| {
            let mut kept = downloading::progress_kept(&entry)?;
            // A seed out of the engine while seeding is paused still says when it stops.
            if entry.state == TorrentState::Seeding {
                kept.seeding_target = Some(seeding::target(
                    &entry,
                    &self.settings.get().torrents.seeding,
                ));
            }
            Some(kept)
        });
        let magnet_link = entry
            .link
            .clone()
            .or_else(|| written_magnet(&entry, Written::Whole));
        Torrent {
            id: entry.id,
            info_hash: entry.hash().map(str::to_owned),
            v1_hash: entry.v1,
            v2_hash: entry.v2,
            link: entry.link,
            magnet_link,
            name: Some(entry.name).filter(|name| !name.is_empty()),
            custom_name: entry.custom_name,
            state: entry.state,
            problem: entry.problem,
            reading_since,
            video,
            destination,
            folder: entry.folder,
            rule_id: entry.rule_id,
            download_folder: entry.download_folder,
            trackers: entry
                .trackers
                .iter()
                .map(|url| TorrentTracker::of(url))
                .collect(),
            progress,
            hold,
            added_at: entry.added_at,
            finished_at: entry.finished_at,
            last_download,
            start_when_read: entry.start_when_read,
            unpacking,
            unpack_problem,
            files_changed,
            move_to: entry.move_to,
            moved,
            extracted_to: entry.extracted_to,
            archives_cleaned: entry.archives_cleaned,
            copied: entry.origin == Origin::Copied,
        }
    }

    /// Whether a torrent whose file list was just read starts by itself: when Start was pressed meanwhile, or, for one
    /// copied or sent by the clipboard shortcut, when Download Right Away says so (the last rule that does, else
    /// Settings). Never one the history has: it waits, saying so, as a link in Pending does.
    fn starts_once_read(&self, entry: &Entry) -> bool {
        let Some(video) = video_of(entry) else {
            return false;
        };
        if !entry.skip_duplicate
            && matches!(
                self.history.last_download(&video.site, &video.video_id),
                Ok(Some(_))
            )
        {
            return false;
        }
        if entry.start_when_read {
            return true;
        }
        if !matches!(
            entry.origin,
            Origin::Copied | Origin::Sent | Origin::Folder | Origin::Opened | Origin::Browser
        ) {
            return false;
        }
        let settings = self.settings.get();
        rules::download_right_away(
            &settings.rules.list,
            &RuleSubject {
                video: &video,
                preset: None,
                file_types: &settings.file_types,
                known_size: None,
            },
        )
        .unwrap_or(settings.adding.download_right_away)
    }

    /// A torrent downloaded before ticks only the files its downloads so far left out, as a shared folder's link does
    /// (`History::left_out_shared_files`); one whose downloads took every file keeps every tick.
    fn tick_left_out(&self, entry: &mut Entry) {
        let Some(video) = video_of(entry) else {
            return;
        };
        if let (Ok(Some(left_out)), Some(files)) = (
            self.history.left_out_shared_files(&video),
            entry.files.as_mut(),
        ) {
            let left_out: HashSet<u32> = left_out.into_iter().collect();
            for (index, file) in files.iter_mut().enumerate() {
                file.picked = u32::try_from(index).is_ok_and(|index| left_out.contains(&index));
            }
        }
    }

    /// Where the rules send a torrent, as they would a shared folder's files: the rule `picked` for it first. A torrent
    /// no rule places goes in its root folder (`torrent_root`), and a rule's folder that isn't a full path is inside it.
    fn destination(&self, video: &VideoInfo, picked: Option<&str>) -> Destination {
        let settings = self.settings.get();
        rules::destination(
            &settings.rules.list,
            &RuleSubject {
                video,
                preset: None,
                file_types: &settings.file_types,
                known_size: None,
            },
            picked,
            &self.torrent_root(Some(video), picked),
        )
    }

    pub(super) fn root_not_chosen(&self) -> bool {
        self.settings.get().torrents.root == TorrentRoot::NotChosen
    }

    /// A torrent's root folder (TSUN-083): the rules' Torrent Folder (the rule `picked` for it first), else Settings →
    /// Torrents → Torrent Folder, else the download folder. A rule's folder that isn't a full path is inside Settings'.
    /// Without the torrent (`video` `None`), Settings' alone.
    pub(super) fn torrent_root(&self, video: Option<&VideoInfo>, picked: Option<&str>) -> PathBuf {
        let settings = self.settings.get();
        let global = settings
            .torrents
            .root
            .resolved(&settings.downloads.resolved_folder());
        let by_rule = video.and_then(|video| {
            rules::torrent_folder_rule(
                &settings.rules.list,
                &RuleSubject {
                    video,
                    preset: None,
                    file_types: &settings.file_types,
                    known_size: None,
                },
                picked,
            )
        });
        match by_rule {
            Some(decided) => {
                let folder = PathBuf::from(decided.folder);
                if folder.is_absolute() {
                    folder
                } else {
                    global.join(folder)
                }
            }
            None => global,
        }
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

/// A torrent as `list` gathers it, with what's known of it only while the app runs.
struct Shown {
    entry: Entry,
    reading_since: Option<i64>,
    progress: Option<TorrentProgress>,
    hold: Option<Hold>,
    unpacking: bool,
    unpack_problem: Option<DownloadError>,
    files_changed: Option<String>,
    moved: Option<u64>,
}

/// Files a removed torrent leaves to be deleted, once the list's lock is let go.
enum Deletion {
    /// One the engine has.
    InEngine(i64),
    /// One the engine hasn't any more, which downloaded into its folder before.
    Left(TorrentJob),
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

/// Why a torrent waits for Pause Everything (`Hold::Paused`): it waits in line, or for its file list to be read,
/// while the torrents are paused, or it's a seed while seeding is.
fn paused_hold(state: &Contents, entry: &Entry) -> Option<Hold> {
    let held = match entry.state {
        TorrentState::Waiting => state.paused.torrents,
        TorrentState::GettingFileList => {
            state.paused.torrents && !state.reading.contains_key(&entry.id)
        }
        TorrentState::Seeding => state.paused.seeding && !state.in_engine.contains(&entry.id),
        _ => false,
    };
    held.then_some(Hold::Paused)
}

/// The oldest magnet link waiting to have its file list read, marked as being read. None while the torrents are paused
/// (Pause Everything).
fn claim(state: &mut Contents) -> Option<Turn> {
    if state.closed || state.paused.torrents {
        return None;
    }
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
            thumbnail_url: None,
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
            .or_else(|| written_magnet(entry, Written::HashesOnly))
            .unwrap_or_default(),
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
        trackers: entry.trackers.clone(),
        direct: None,
        checksum: None,
    })
}

/// What a magnet link written for a torrent holds.
enum Written {
    /// Its hashes alone: the history's link to it.
    HashesOnly,
    /// Its hashes, its name and its trackers: Copy Magnet Link's.
    Whole,
}

/// A magnet link to a torrent, for one added as a .torrent file: `urn:btih:` for its v1 hash, `urn:btmh:` for its v2
/// one (a SHA-256 multihash), or both for a hybrid (`MagnetLink::written`). `None` without a hash.
fn written_magnet(entry: &Entry, holding: Written) -> Option<String> {
    let whole = matches!(holding, Written::Whole);
    MagnetLink {
        v1: entry.v1.clone(),
        v2: entry.v2.clone(),
        name: Some(entry.name.clone()).filter(|name| whole && !name.is_empty()),
        trackers: if whole {
            entry.trackers.clone()
        } else {
            Vec::new()
        },
    }
    .written()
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

pub(super) fn unique_ids(ids: &[i64]) -> Vec<i64> {
    let mut seen = HashSet::with_capacity(ids.len());
    ids.iter().copied().filter(|id| seen.insert(*id)).collect()
}

fn normalize_rule_id(rule_id: Option<String>) -> Option<String> {
    rule_id
        .map(|rule_id| rule_id.trim().to_owned())
        .filter(|rule_id| !rule_id.is_empty())
}

fn seconds_since_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

pub(super) fn milliseconds_since_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

#[cfg(test)]
mod tests;
