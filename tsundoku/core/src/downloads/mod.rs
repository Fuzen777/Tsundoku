//! The download queue: videos, posts of images and file hosts' files waiting, running (a few at a time), stopped, done or failed, kept in `tsundoku.db` so
//! they come back after a restart. A finished download is recorded in the history. See
//! `DOCUMENTATION/Docs/Download Pipeline.md`.

mod direct_runner;
pub(crate) mod file_answer;
mod file_runner;
mod holds;
mod novel_runner;
mod post_runner;
mod progress;
mod relink;
mod room_check;
mod run;
mod runner;
mod store;
mod unpacking;
mod window_offer;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use sha2::{Digest, Sha256};

use self::direct_runner::DirectRuntime;
pub use self::direct_runner::{BrowserCookies, DirectFile, DirectJob, OpenedStream};
pub(crate) use self::file_runner::free_name;
pub(crate) use self::holds::same_browser;
pub use self::holds::{Hold, Recovery};
use self::holds::{PasswordTries, asked_to_slow_down, watch_holds};
pub use self::relink::RelinkOptions;
use self::room_check::Reserved;
pub use self::run::{Notice, NoticeKind, QueueRun, RunEvent, RunSummary, TaskbarProgress, notices};
pub use self::runner::{JobOutcome, JobRunner, JobSpec, PostJob, ToolRunner};
use self::store::QueueStore;
pub use self::unpacking::{DownloadedFiles, OpenedWith, UnpackJob};
pub use self::window_offer::{JobOffer, OFFER_WAIT, WindowAnswer, WindowOffer, WindowReply};
use crate::browser::{BrowserStream, SentHeader, StreamKind};
use crate::browsers::{self, CookieSource};
use crate::cancel::CancelToken;
use crate::database::Database;
use crate::debug_log::{self, Area};
use crate::history::{
    History, HistoryError, NewDownload, PastDownload, RuleDetails, SavedFile, canonical_url,
};
use crate::hosts::page_names::NamedFile;
use crate::hosts::windowed;
use crate::listing::ListingKind;
use crate::metadata::{DirectDetails, PreviewError, VideoInfo};
use crate::packages::{Package, PackageEditSummary, PackageError, PackageStore};
use crate::passwords::{KnownPasswords, Password};
use crate::pixiv_account;
use crate::post_names::{self, PostNameError};
use crate::presets::{Preset, PresetError, PresetManager};
use crate::rename::RenameMove;
use crate::room::{DiskSpace, SystemDisks};
use crate::rules::{self, Destination, DestinationSource, RuleSubject, RuleUnpacking};
use crate::settings::{DownloadSettings, NO_LIMIT, Settings, SettingsStore, UnpackSettings};
use crate::site_limits::{SiteLimits, now_ms};
use crate::sites;
use crate::sync::lock;
use crate::tools::{ToolId, ToolManager};
use crate::torrents::TorrentError;
use crate::unpack::UnpackProblem;

/// Logs older than this are deleted at startup.
const LOG_LIFETIME: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// The most downloads that can run at once, all together or from one site, short of no limit (`settings::NO_LIMIT`,
/// which only Downloads at Once and Downloads per Site offer, not a paced site's own).
pub const MAX_AT_ONCE: u32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum QueueState {
    Waiting,
    Running,
    /// Stopped by the user, or running when the app closed. Its partial files are kept, so Resume continues.
    Stopped,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QueueItem {
    #[ts(type = "number")]
    pub id: i64,
    pub video: VideoInfo,
    /// The preset as it was when the video was added, so editing the preset doesn't change the download. `None`
    /// for a post of images, whose files are kept as the site gives them.
    pub preset: Option<crate::presets::Preset>,
    /// Where the file goes, or a post's files: the site's folder in the posts folder.
    pub folder: String,
    /// The folder was picked for this download (`set_folder`, or picked before it was added) rather than given by the
    /// rules.
    #[serde(default)]
    pub folder_chosen: bool,
    /// The rule picked for this download in Pending, by its ID, which decides everything it sets before any other
    /// (`rules::destination`): the folder it was given when added, and again when its folder goes back to the rules'.
    /// `None` when none was.
    #[serde(default)]
    pub rule_id: Option<String>,
    /// What gave it its folder when the rules did, decided when it was added (or when its folder went back to the
    /// rules'), so the Downloads view groups it by that rather than by what the rules would say now. `None` for a folder
    /// picked for it, and for downloads added before it was kept.
    #[serde(default)]
    pub folder_from: Option<FolderFrom>,
    /// The channel, playlist or account it was picked from (the picker's Download Selected, or a watched source's),
    /// which the Queue shows its downloads together under. `None` for a link added on its own.
    #[serde(default)]
    pub source: Option<QueueSource>,
    /// How a post's files, or a file host's one file, are named by a rule when it was added (`rules::file_name`), or
    /// `None` for Settings' name or the file's own, and for a video. The UI doesn't need it.
    #[serde(skip)]
    #[ts(skip)]
    pub file_name: Option<String>,
    /// User-supplied stem (single file) or folder name (multi-file), persisted so renames apply across restarts.
    #[serde(default)]
    pub custom_name: Option<String>,
    /// Title originally read from the source before the user renamed this download.
    #[serde(skip)]
    #[ts(skip)]
    pub original_title: Option<String>,
    /// Where its files go once it's done, when it was renamed while it ran and its new name's rule was followed
    /// (`rename_following`). Kept through a pause and a restart; picking a folder or a package for it drops it.
    #[serde(skip)]
    #[ts(skip)]
    pub move_when_done: Option<PlannedMove>,
    pub state: QueueState,
    /// Download Again with the same preset: replace the file made before.
    pub overwrite: bool,
    /// In seconds since 1970.
    #[ts(type = "number")]
    pub added_at: i64,
    /// Once done.
    pub result: Option<DownloadResult>,
    /// Once failed.
    pub error: Option<DownloadError>,
    /// The latest progress, while running.
    pub progress: Option<DownloadProgress>,
    /// Why it waits instead of starting, and until when: its site asked to slow down, or the hourly limit is reached.
    /// Worked out again whenever the queue schedules, so it isn't saved.
    #[serde(default)]
    pub hold: Option<Hold>,
    /// What its automatic retries have done so far: kept in memory only, so the UI never sees it.
    #[serde(skip)]
    #[ts(skip)]
    pub recovery: Recovery,
    /// A file host's download addresses caught in the check window or pasted (`hosts::check`), which its next runs
    /// download from while they still lead to the files. In memory only.
    #[serde(skip)]
    #[ts(skip)]
    pub caught_links: Vec<String>,
    /// Its files when its archives weren't all unpacked (stopped while unpacking, or one failed), so Resume or Retry
    /// only unpacks them. In memory only: after a restart, a run finds its files already there.
    #[serde(skip)]
    #[ts(skip)]
    pub unpack_files: Option<DownloadedFiles>,
    /// The password that opens its link, when it needs one: typed by the person, kept by the history, or one Tsundoku
    /// knows that a run is trying (`try_next_password`). Saved with the item once it opened the link, never sent to
    /// the UI.
    #[serde(skip)]
    #[ts(skip)]
    pub password: Option<Password>,
    /// The password the person typed for an archive it brought that none of the known ones opened
    /// (`enter_archive_password`), tried on its archives with them. In memory only, like `unpack_files`.
    #[serde(skip)]
    #[ts(skip)]
    pub archive_password: Option<Password>,
    /// A direct HTTP file download (`direct_runner`: taken from the browser, or pasted directly): URL, file name,
    /// expected size, browser name, container store ID. Contains NO cookies or auth headers.
    #[serde(skip)]
    #[ts(skip)]
    pub direct: Option<DirectFile>,
    /// The matching past download in History when a browser download was paused on Downloaded Before (`take_direct_duplicate`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub previous_download: Option<PastDownload>,
    /// Named package ID (`packages.id`), if assigned.
    #[serde(default)]
    #[ts(type = "number | null")]
    pub package_id: Option<i64>,
    /// Unified `Browser · Profile · Container` cookie source override for this download.
    #[serde(default)]
    pub cookie_source: Option<CookieSource>,
    /// Alternate mirror and alias URLs known for this download (`queue_items.mirrors`).
    #[serde(default)]
    pub mirrors: Vec<crate::mirrors::MirrorEntry>,
    /// Optional video clip start/end bounds (`yt-dlp --download-sections`; `TSUN-131`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub clip_range: Option<crate::clip::ClipRange>,
    /// Re-encode at clip boundaries (`yt-dlp --force-keyframes-at-cuts`; `TSUN-131`).
    #[serde(default)]
    pub exact_cut: bool,
}

/// A folder a running download's files move to once it's done (`QueueItem::move_when_done`), and what gave it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedMove {
    pub folder: String,
    pub folder_from: Option<FolderFrom>,
}

/// What gave a download its folder (`QueueItem::folder_from`), as the rules decided when it was added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum FolderFrom {
    /// A rule, by its ID, which stays the same when the rules are reordered or renamed.
    Rule { id: String },
    /// The preset's own folder.
    Preset,
    /// The download folder (Settings → Downloads).
    DownloadFolder,
    /// A named download package (`packages`).
    Package {
        #[ts(type = "number")]
        id: i64,
        name: String,
    },
}

/// How much of a log the Queue's log viewer shows: its end.
const LOG_VIEW_BYTES: u64 = 256 * 1024;

/// The end of a download's log, as the Queue's log viewer shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DownloadLog {
    pub text: String,
    /// The log is longer: only its end is here.
    pub cut: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DownloadResult {
    pub file_path: String,
    #[ts(type = "number | null")]
    pub file_size: Option<i64>,
    /// The download in the history, to open the file through it.
    #[ts(type = "number")]
    pub download_id: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DownloadProgress {
    pub stage: DownloadStage,
    /// From 0 to 1, within the current stage, when known.
    pub fraction: Option<f64>,
    #[ts(type = "number | null")]
    pub downloaded_bytes: Option<u64>,
    #[ts(type = "number | null")]
    pub total_bytes: Option<u64>,
    /// In bytes per second.
    pub speed: Option<f64>,
    /// Seconds left.
    #[ts(type = "number | null")]
    pub eta: Option<u64>,
    /// Completed files in a multi-file post or shared folder, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub files_done: Option<u32>,
    /// Total files expected in a multi-file post or shared folder, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub files_total: Option<u32>,
}

impl DownloadProgress {
    pub fn at(stage: DownloadStage) -> Self {
        Self {
            stage,
            fraction: None,
            downloaded_bytes: None,
            total_bytes: None,
            speed: None,
            eta: None,
            files_done: None,
            files_total: None,
        }
    }

    /// Whether this snapshot represents actual transferred data rather than an unstarted or countdown state.
    pub fn has_meaningful_progress(&self) -> bool {
        if self.stage == DownloadStage::Countdown {
            return false;
        }
        self.fraction.is_some_and(|fraction| fraction > 0.0)
            || self.downloaded_bytes.is_some_and(|bytes| bytes > 0)
            || self.files_done.is_some_and(|files| files > 0)
    }

    /// Frozen snapshot kept when a download is paused, stripping live speed and ETA.
    pub fn paused_snapshot(&self) -> Option<Self> {
        self.has_meaningful_progress().then(|| Self {
            speed: None,
            eta: None,
            ..self.clone()
        })
    }
}

/// Sent to the UI while a download runs.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DownloadProgressEvent {
    #[ts(type = "number")]
    pub id: i64,
    pub progress: DownloadProgress,
}

/// One download for `DownloadQueue::add_many`, such as an item picked from a channel.
#[derive(Debug, Clone, PartialEq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QueuePick {
    pub video: VideoInfo,
    /// The preset for a video; `None` for a post or a file host's link, whose files are kept as they are.
    pub preset_id: Option<String>,
    /// Download Again with the same preset: replace the file made before.
    pub overwrite: bool,
    /// A folder picked for it instead of the one the rules give.
    #[serde(default)]
    pub folder: Option<String>,
    /// Per-item one-off quality selection from the quality modal (`TSUN-113`).
    #[serde(default)]
    #[ts(optional)]
    pub quality: Option<crate::formats::QualitySelection>,
    /// Optional video clip start/end bounds (`TSUN-131`).
    #[serde(default)]
    #[ts(optional)]
    pub clip_range: Option<crate::clip::ClipRange>,
    /// Re-encode at clip boundaries (`TSUN-131`).
    #[serde(default)]
    pub exact_cut: bool,
}

/// What a download was picked from: a channel, playlist or account, as its listing was read. Saved with the download,
/// so the Queue keeps showing the downloads picked from one source together, under its name and picture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QueueSource {
    /// The listing's own page, which tells sources apart: every pick from one channel shares it, whether from its
    /// picker or as a watched source.
    pub url: String,
    pub kind: ListingKind,
    /// The channel's, playlist's or account's name.
    pub name: String,
    /// The site as people know it ("youtube.com").
    pub site_name: String,
    /// The channel's or account's picture, or a playlist's first thumbnail.
    pub thumbnail_url: Option<String>,
    /// Unified `Browser · Profile · Container` cookie source captured or picked for this source.
    #[serde(default)]
    pub cookie_source: Option<CookieSource>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DownloadStage {
    /// yt-dlp is reading the video's page.
    Starting,
    DownloadingVideo,
    DownloadingAudio,
    /// A single file with both, or a format whose kind isn't known.
    Downloading,
    Merging,
    /// Extracting or converting audio, or remuxing video into the preset's container.
    Converting,
    Embedding,
    /// Anything else yt-dlp does after downloading, such as SponsorBlock.
    Processing,
    /// Moving the file into its folder.
    Finishing,
    /// A file host's countdown before a free download (1fichier's), with the seconds left as `eta`.
    Countdown,
    /// Unpacking an archive the download brought (`unpacking`), with the bytes written of what it holds.
    Unpacking,
}

/// Why a download, or an action on the queue, failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum DownloadError {
    /// yt-dlp, gallery-dl for a post, or a file host failed, or the tool couldn't run; its error, sorted as a
    /// preview's is.
    #[error("download failed: {error}")]
    YtDlp { error: PreviewError },
    /// The destination or temporary folder couldn't be made.
    #[error("couldn't make {path}: {detail}")]
    Folder { path: String, detail: String },
    /// yt-dlp finished without saying which file it made.
    #[error("yt-dlp didn't report a file")]
    NoFile,
    #[error("preset: {error}")]
    Preset { error: PresetError },
    /// The video is already in the queue and not done.
    #[error("already in the queue")]
    AlreadyQueued,
    #[error("no such item in the queue")]
    NotFound,
    /// A file host's file didn't match its checksum (MEGA's MAC, MediaFire's SHA-256). It was deleted, so Retry
    /// downloads it again.
    #[error("{file} arrived damaged")]
    Damaged { file: String },
    /// The file the check window was saving (a host whose download runs in the window) didn't arrive: the window was
    /// closed, the download stopped, or the site ended it.
    #[error("the download in {site}'s check window stopped")]
    WindowDownloadStopped { site: String },
    /// The action doesn't fit the item's state, such as Retry on one that didn't fail.
    #[error("not possible in this state")]
    WrongState,
    /// The queue or the history couldn't be saved.
    #[error("couldn't save: {detail}")]
    Storage { detail: String },
    /// A speed limit yt-dlp wouldn't understand.
    #[error("{value} isn't a speed limit")]
    InvalidRateLimit { value: String },
    /// A value Settings → Torrents can't take, by the setting's name: a port below 1024, say.
    #[error("not a value {setting} takes")]
    InvalidTorrentSetting { setting: String },
    /// A name for posts' files (Settings → Posts of Images) that could lose files, or that Windows refuses.
    #[error("post file name: {error}")]
    PostFileName { error: PostNameError },
    /// A post or a shared folder with every file unticked.
    #[error("no file is picked")]
    NothingPicked,
    /// A shared folder none of whose picked files is in it any more: they were moved, renamed or deleted since the
    /// link was read. The download doesn't fall back to the whole folder.
    #[error("the files picked are no longer in the shared folder")]
    PickedFilesGone,
    /// A torrent's engine couldn't do what was asked, such as deleting its files.
    #[error("{error}")]
    Torrent { error: TorrentError },
    /// Settings → Torrents → Torrent Folder hasn't been chosen yet (`TorrentRoot::NotChosen`), so no torrent may start.
    #[error("choose a torrent folder before starting a torrent")]
    TorrentRootNotChosen,
    /// The clipboard shortcut picked in Settings → Adding Links is taken by another app, so Windows won't give it to
    /// Tsundoku.
    #[error("{keys} is taken by another app")]
    ShortcutTaken { keys: String },
    /// An archive the download brought couldn't be unpacked (Settings → Archives); the files are kept, and Retry
    /// unpacks again without downloading.
    #[error("couldn't unpack {archive}: {problem}")]
    Unpack {
        archive: String,
        problem: UnpackProblem,
    },
    /// A direct HTTP download link from the browser expired or refused resume (`direct_runner`).
    #[error("the download link from {site} expired")]
    DirectLinkExpired { site: String, page: String },
    /// Replacement link supplied to Relink is not an http or https address.
    #[error("replacement link must be an http or https address")]
    RelinkInvalidUrl,
    /// Optional header entered in Relink failed validation (detail never contains header values).
    #[error("invalid request header: {detail}")]
    RelinkInvalidHeader { detail: String },
    /// Item cannot be relinked (wrong download kind, multi-file, or post/video/torrent).
    #[error("this download can't be relinked")]
    RelinkUnsupported,
    /// Expected or reported byte size could not be determined for a safe relink.
    #[error("couldn't verify file size for relink")]
    RelinkSizeUnknown,
    /// Replacement link reported a different total byte size than the existing download.
    #[error("file size doesn't match (expected {expected} bytes, got {actual} bytes)")]
    RelinkSizeMismatch {
        #[ts(type = "number")]
        expected: u64,
        #[ts(type = "number")]
        actual: u64,
    },
    /// Replacement server does not support HTTP Range requests needed to resume partial files.
    #[error("server doesn't support resuming from partial files")]
    RelinkRangeUnsupported,
    /// Replacement file host link does not resolve to exactly one file.
    #[error("replacement link doesn't point to a single file")]
    RelinkNotSingleFile,
    /// Replacement link answered with an HTML page instead of the file.
    #[error("replacement link returned a web page instead of the file")]
    RelinkNotAFile,
    /// Replacement link refused the probe request with an HTTP error status.
    #[error("replacement link refused the request (HTTP {status})")]
    RelinkHttpStatus { status: u16 },
    /// A file or folder name is invalid on Windows.
    #[error("{detail}")]
    InvalidName { detail: String },
    /// Renaming would overwrite an existing file or folder on disk.
    #[error("{path} already exists")]
    NameTaken { path: String },
    #[error("{error}")]
    Package {
        #[from]
        error: PackageError,
    },
    #[error("unexpected error: {detail}")]
    Unexpected { detail: String },
}

/// A browser download accepted into Tsundoku in Take mode.
pub struct TakenDirect {
    pub offer: crate::browser::Offer,
    pub browser: Option<String>,
    pub size: u64,
    pub response: Option<reqwest::blocking::Response>,
}

/// A browser download finished by the browser in Take mode and handed to Tsundoku to move, unpack, and record.
pub struct AdoptedDirect {
    pub offer: crate::browser::Offer,
    pub browser: Option<String>,
    pub source_path: PathBuf,
    pub size: Option<u64>,
}

/// What a new download is added with besides its video and preset: each `None` for a link added as the rules say.
#[derive(Default)]
pub struct QueueAddOptions {
    /// A folder picked for it instead of the one the rules give.
    pub folder: Option<String>,
    /// The rule picked for it in Pending, by its ID, deciding what it sets before any other.
    pub rule_id: Option<String>,
    /// The password that opened its link.
    pub password: Option<Password>,
    /// What it was picked from.
    pub source: Option<QueueSource>,
    /// User-supplied custom name forwarded from Pending.
    pub custom_name: Option<String>,
    /// Named package ID (`packages.id`), overriding automatic rules' folder when no one-off `folder` is given.
    pub package_id: Option<i64>,
    /// Unified `Browser · Profile · Container` cookie source override.
    pub cookie_source: Option<CookieSource>,
    /// In-memory browser stream headers (`Cookie`, `Referer`, …).
    pub headers: Vec<SentHeader>,
    /// Pre-built custom preset snapshot from an on-the-fly quality pick (`TSUN-113`).
    pub custom_preset: Option<Preset>,
    /// Alternate mirrors and alias URLs carried over from Preview or Pending (`TSUN-121`).
    pub mirrors: Vec<crate::mirrors::MirrorEntry>,
    /// Optional video clip start/end bounds (`TSUN-131`).
    pub clip_range: Option<crate::clip::ClipRange>,
    /// Re-encode at clip boundaries (`TSUN-131`).
    pub exact_cut: bool,
}

/// IPC options for adding a single video or post to the queue.
#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QueueAddParams {
    pub folder: Option<String>,
    pub rule_id: Option<String>,
    pub password: Option<String>,
    #[ts(type = "number | null")]
    pub package_id: Option<i64>,
    pub cookie_source: Option<CookieSource>,
    #[serde(default)]
    #[ts(optional)]
    pub quality: Option<crate::formats::QualitySelection>,
    #[serde(default)]
    pub mirrors: Vec<crate::mirrors::MirrorEntry>,
    #[serde(default)]
    #[ts(optional)]
    pub clip_range: Option<crate::clip::ClipRange>,
    #[serde(default)]
    pub exact_cut: bool,
}

impl From<QueueAddParams> for QueueAddOptions {
    fn from(params: QueueAddParams) -> Self {
        Self {
            folder: params.folder,
            rule_id: params.rule_id,
            password: params.password.and_then(Password::new),
            package_id: params.package_id,
            cookie_source: params.cookie_source.and_then(CookieSource::normalized),
            mirrors: params.mirrors,
            clip_range: params.clip_range,
            exact_cut: params.exact_cut,
            ..Self::default()
        }
    }
}

/// Told about every change, to pass it on to the UI.
pub trait QueueListener: Send + Sync {
    /// The items changed: added, removed, or in a new state.
    fn changed(&self, items: &[QueueItem]);
    /// A running item's progress. Frequent, so separate from `changed`.
    fn progress(&self, id: i64, progress: &DownloadProgress);
    /// Emitted when Windows Long Paths disabled causes tag-list truncation or a path-too-long failure (`TSUN-107`).
    fn long_paths_needed(&self, _notice: crate::system::LongPathsNotice) {}
    /// Emitted when an added link folds into an active download as an alternate mirror (`TSUN-121`).
    fn mirror_folded(&self, _folded: &crate::mirrors::FoldedMirror) {}
}

/// What the source a download was picked from says of it, over the rules, asked when the download runs: a watched
/// source's own choices (`watched::WatchedChoices`), found by the source's page.
pub trait SourceChoices: Send + Sync {
    /// Whether the archives a download picked from `source` brings are unpacked, and where, over every rule and Settings
    /// → Archives, or `None` to leave it to them.
    fn unpacking(&self, source: &QueueSource) -> Option<RuleUnpacking>;

    /// The `Save In` folder template of the watched source matching `source`, beating rules when present.
    fn folder_template(&self, _source: &QueueSource) -> Option<String> {
        None
    }

    /// The `Videos Start As` preset ID of the watched source matching `source`, beating rule presets when present.
    fn preset_id(&self, _source: &QueueSource) -> Option<String> {
        None
    }
}

/// What the tray's one item for the whole queue does: Pause All while anything runs or waits, else Resume All while
/// something is stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WholeQueueAction {
    PauseAll,
    ResumeAll,
}

impl WholeQueueAction {
    /// `None` when there's nothing to pause or resume.
    pub fn for_items(items: &[QueueItem]) -> Option<Self> {
        let any_in = |states: &[QueueState]| items.iter().any(|item| states.contains(&item.state));
        if any_in(&[QueueState::Running, QueueState::Waiting]) {
            Some(Self::PauseAll)
        } else if any_in(&[QueueState::Stopped]) {
            Some(Self::ResumeAll)
        } else {
            None
        }
    }
}

/// What ends a running download early, set before its process is ended.
#[derive(Debug, Clone, PartialEq, Eq)]
enum EndRequest {
    Stop,
    Cancel,
    /// Pause Everything paused the downloads: it goes back in line, waiting, with its partial files (`set_paused`).
    Hold,
    /// Switch active mirror once the running process exits cleanly, deleting partial files from the old host.
    SwitchMirror(String),
}

struct Running {
    cancel: CancelToken,
    end_request: Option<EndRequest>,
    /// Bytes arrived during this run (its progress gave a speed), so if it fails, its retries start over
    /// (`Recovery::after_failure`).
    downloaded: bool,
    started_at: Instant,
    transferred_bytes: u64,
}

#[derive(Default)]
struct QueueContents {
    items: Vec<QueueItem>,
    running: HashMap<i64, Running>,
    /// What the last Clear Finished took, in the queue's order, for Undo to put back.
    cleared: Vec<Cleared>,
}

/// A download Clear Finished took, kept for Undo.
struct Cleared {
    /// Where it was in the queue's items.
    index: usize,
    /// Where it was in the saved queue's order (`QueueStore::take`).
    position: i64,
    item: QueueItem,
}

/// The services the queue uses.
pub struct QueueServices {
    pub database: Arc<Database>,
    pub history: Arc<History>,
    pub tools: Arc<ToolManager>,
    pub presets: Arc<PresetManager>,
    pub settings: Arc<SettingsStore>,
    pub logs_folder: PathBuf,
    pub runner: Arc<dyn JobRunner>,
    pub listener: Arc<dyn QueueListener>,
    /// The watched sources' own choices (`watched::WatchedChoices`), which read only the database, so the downloads
    /// started as the queue opens follow them too.
    pub source_choices: Arc<dyn SourceChoices>,
}

pub struct DownloadQueue {
    state: Mutex<QueueContents>,
    store: QueueStore,
    packages: PackageStore,
    history: Arc<History>,
    tools: Arc<ToolManager>,
    presets: Arc<PresetManager>,
    settings: Arc<SettingsStore>,
    logs_folder: PathBuf,
    /// What each drive has free, to check a download has room before it starts (`room_check`).
    disks: Mutex<Arc<dyn DiskSpace>>,
    runner: Arc<dyn JobRunner>,
    listener: Arc<dyn QueueListener>,
    /// Each site's wait after it answered "too many requests", which the pending links and the preview card follow too.
    limits: SiteLimits,
    /// Settings → Passwords' list and the passwords used before, tried by themselves on a link or an archive that
    /// needs one. The preview card and the pending links use the same.
    passwords: Arc<KnownPasswords>,
    /// What a download's source says of it over the rules: a watched source's own choices.
    source_choices: Arc<dyn SourceChoices>,
    /// In-memory-only runtime state for direct browser downloads (headers and live probe response; never saved).
    direct_runtime: Mutex<HashMap<i64, DirectRuntime>>,
    /// Live bridge to ask the connected browser extension for fresh cookies on resume / retry.
    browser_cookies: Mutex<Option<Weak<dyn BrowserCookies>>>,
    /// The queue's own `Arc`, for the threads it starts.
    myself: Weak<DownloadQueue>,
}

impl DownloadQueue {
    /// Loads the saved queue and starts what's waiting. Items that were running when the app closed come back
    /// stopped. Deletes logs older than 30 days.
    pub fn open(services: QueueServices) -> Result<Arc<Self>, DownloadError> {
        let passwords = Arc::new(KnownPasswords::new(
            Arc::clone(&services.database),
            Arc::clone(&services.settings),
        ));
        let store = QueueStore::new(Arc::clone(&services.database));
        let packages = PackageStore::new(
            Arc::clone(&services.database),
            Arc::clone(&services.settings),
        );
        let mut items = store.load()?;
        for item in &mut items {
            if item.state == QueueState::Running {
                item.state = QueueState::Stopped;
                item.progress = item
                    .progress
                    .as_ref()
                    .and_then(DownloadProgress::paused_snapshot);
                store.update(item)?;
            }
            if matches!(item.state, QueueState::Stopped | QueueState::Failed) {
                runner::shield_temp_files(&temp_folder(item));
            }
            // Downloaded before the history kept its link (0.4.16).
            if let (QueueState::Done, Some(result)) = (item.state, &item.result) {
                keep_file_link(&services.history, item, result.download_id);
            }
        }
        prune_logs(&services.logs_folder, LOG_LIFETIME);
        let queue = Arc::new_cyclic(|myself| Self {
            state: Mutex::new(QueueContents {
                items,
                running: HashMap::new(),
                cleared: Vec::new(),
            }),
            store,
            packages,
            history: services.history,
            tools: services.tools,
            presets: services.presets,
            settings: services.settings,
            logs_folder: services.logs_folder,
            disks: Mutex::new(Arc::new(SystemDisks)),
            runner: services.runner,
            listener: services.listener,
            limits: SiteLimits::new(),
            passwords,
            source_choices: services.source_choices,
            direct_runtime: Mutex::new(HashMap::new()),
            browser_cookies: Mutex::new(None),
            myself: myself.clone(),
        });
        queue.schedule();
        let watching = Arc::downgrade(&queue);
        thread::spawn(move || watch_holds(&watching));
        Ok(queue)
    }

    pub fn items(&self) -> Vec<QueueItem> {
        lock(&self.state).items.clone()
    }

    /// Settings → Passwords' list and the passwords used before, which the preview card and the pending links try
    /// too.
    pub fn passwords(&self) -> &Arc<KnownPasswords> {
        &self.passwords
    }

    /// Whether the video is in the queue and not done yet.
    pub fn contains(&self, site: &str, video_id: &str) -> bool {
        lock(&self.state).items.iter().any(|item| {
            item.state != QueueState::Done
                && item.video.site == site
                && item.video.video_id == video_id
        })
    }

    /// Whether the video is in the queue and not done yet, unless it waits for a check that `video`, the Download
    /// button's own link, gets past (`pass_check_with`): what the preview card and Pending call "in the queue".
    pub fn contains_video(&self, video: &VideoInfo) -> bool {
        self.contains(&video.site, &video.video_id) && !self.check_takes(&video.url)
    }

    /// Whether the video (or any of its mirrors / cross-host file identity) is already in the queue and not done yet.
    pub fn contains_video_or_mirror(
        &self,
        video: &VideoInfo,
        mirrors: &[crate::mirrors::MirrorEntry],
    ) -> bool {
        if self.contains_video(video) {
            return true;
        }
        let mut keys: HashSet<String> = HashSet::new();
        keys.insert(crate::mirrors::canonical_mirror_url(&video.url));
        for mirror in mirrors {
            let key = crate::mirrors::canonical_mirror_url(&mirror.url);
            if !key.is_empty() {
                keys.insert(key);
            }
        }
        lock(&self.state).items.iter().any(|item| {
            if item.state == QueueState::Done {
                return false;
            }
            if crate::mirrors::same_file_identity(&item.video, video) {
                return true;
            }
            let item_key = crate::mirrors::canonical_mirror_url(&item.video.url);
            keys.contains(&item_key)
                || item
                    .mirrors
                    .iter()
                    .any(|mirror| keys.contains(&crate::mirrors::canonical_mirror_url(&mirror.url)))
        })
    }

    /// Evaluates active queue membership for a batch of `(video, mirrors)` queries under one queue lock.
    pub(crate) fn in_queue_flags(
        &self,
        queries: &[Option<(&VideoInfo, &[crate::mirrors::MirrorEntry])>],
    ) -> Vec<bool> {
        if queries.iter().all(Option::is_none) {
            return vec![false; queries.len()];
        }
        let state = lock(&self.state);
        let active: Vec<&QueueItem> = state
            .items
            .iter()
            .filter(|item| item.state != QueueState::Done)
            .collect();
        if active.is_empty() {
            return vec![false; queries.len()];
        }
        let active_site_ids: HashSet<(&str, &str)> = active
            .iter()
            .map(|item| (item.video.site.as_str(), item.video.video_id.as_str()))
            .collect();
        let mut active_canon_urls: HashSet<String> = HashSet::new();
        let mut active_with_file_id: Vec<&VideoInfo> = Vec::new();
        for item in &active {
            let item_key = crate::mirrors::canonical_mirror_url(&item.video.url);
            if !item_key.is_empty() {
                active_canon_urls.insert(item_key);
            }
            for mirror in &item.mirrors {
                let mirror_key = crate::mirrors::canonical_mirror_url(&mirror.url);
                if !mirror_key.is_empty() {
                    active_canon_urls.insert(mirror_key);
                }
            }
            if crate::mirrors::file_identity(&item.video).is_some() {
                active_with_file_id.push(&item.video);
            }
        }
        queries
            .iter()
            .map(|query| {
                let Some((video, mirrors)) = query else {
                    return false;
                };
                if active_site_ids.contains(&(video.site.as_str(), video.video_id.as_str())) {
                    return true;
                }
                let video_key = crate::mirrors::canonical_mirror_url(&video.url);
                if !video_key.is_empty() && active_canon_urls.contains(&video_key) {
                    return true;
                }
                if mirrors.iter().any(|mirror| {
                    let mirror_key = crate::mirrors::canonical_mirror_url(&mirror.url);
                    !mirror_key.is_empty() && active_canon_urls.contains(&mirror_key)
                }) {
                    return true;
                }
                active_with_file_id
                    .iter()
                    .any(|item_video| crate::mirrors::same_file_identity(item_video, video))
            })
            .collect()
    }

    /// Whether a download not done yet has this address or any attached mirror sharing its canonical URL.
    pub fn has_link(&self, url: &str) -> bool {
        let canon = crate::mirrors::canonical_mirror_url(url);
        lock(&self.state).items.iter().any(|item| {
            item.state != QueueState::Done
                && (item.video.url == url
                    || crate::mirrors::canonical_mirror_url(&item.video.url) == canon
                    || item
                        .mirrors
                        .iter()
                        .any(|mirror| crate::mirrors::canonical_mirror_url(&mirror.url) == canon))
        })
    }

    /// Folds an incoming video's URL (and any discovered mirrors) into a matching active queue item instead of
    /// duplicating it. Returns `Some(FoldedMirror)` when a match was found and at least one new mirror was attached.
    pub fn fold_mirror_for_video(
        &self,
        video: &VideoInfo,
        incoming_mirrors: &[crate::mirrors::MirrorEntry],
    ) -> Result<Option<crate::mirrors::FoldedMirror>, DownloadError> {
        let incoming_canon = crate::mirrors::canonical_mirror_url(&video.url);
        let incoming_keys: HashSet<String> = std::iter::once(incoming_canon.clone())
            .chain(
                incoming_mirrors
                    .iter()
                    .map(|mirror| crate::mirrors::canonical_mirror_url(&mirror.url)),
            )
            .filter(|key| !key.is_empty())
            .collect();
        let folded = {
            let mut state = lock(&self.state);
            let Some(item) = state.items.iter_mut().find(|item| {
                if item.state == QueueState::Done {
                    return false;
                }
                if item.video.site == video.site && item.video.video_id == video.video_id {
                    return !incoming_mirrors.is_empty();
                }
                if crate::mirrors::same_file_identity(&item.video, video) {
                    return true;
                }
                let active_canon = crate::mirrors::canonical_mirror_url(&item.video.url);
                incoming_keys.contains(&active_canon)
                    || item.mirrors.iter().any(|mirror| {
                        incoming_keys.contains(&crate::mirrors::canonical_mirror_url(&mirror.url))
                    })
            }) else {
                return Ok(None);
            };
            let before_len = item.mirrors.len();
            let mut changed = false;
            if !incoming_mirrors.is_empty() || item.video.url != video.url {
                changed |= crate::mirrors::ensure_mirror(
                    &mut item.mirrors,
                    crate::mirrors::mirror_from_video(
                        &item.video,
                        crate::mirrors::MirrorStatus::Ready,
                    ),
                );
            }
            changed |= crate::mirrors::ensure_mirror(
                &mut item.mirrors,
                crate::mirrors::mirror_from_video(video, crate::mirrors::MirrorStatus::Ready),
            );
            changed |= crate::mirrors::merge_mirrors(&mut item.mirrors, incoming_mirrors);
            if !changed {
                return Ok(None);
            }
            self.store.update(item)?;
            let added_new = item.mirrors.len() > before_len
                || crate::mirrors::canonical_mirror_url(&item.video.url) != incoming_canon;
            added_new.then(|| crate::mirrors::FoldedMirror {
                title: item.video.title.clone(),
                host_name: crate::mirrors::display_host_name(&video.url, Some(&video.site_name)),
                target: crate::mirrors::FoldTarget::Queue,
                target_id: item.id,
            })
        };
        if folded.is_some() {
            self.notify();
        }
        Ok(folded)
    }

    /// Switches a queue item to `mirror_url`, clearing partial files from the previous host and requeuing it.
    pub fn switch_mirror(&self, id: i64, mirror_url: &str) -> Result<QueueItem, DownloadError> {
        let target_canon = crate::mirrors::canonical_mirror_url(mirror_url);
        let updated = {
            let mut state = lock(&self.state);
            let target_url = {
                let item = find(&mut state.items, id)?;
                if item.state == QueueState::Done {
                    return Err(DownloadError::WrongState);
                }
                let target = item
                    .mirrors
                    .iter()
                    .find(|mirror| {
                        mirror.kind == crate::mirrors::MirrorKind::Mirror
                            && crate::mirrors::canonical_mirror_url(&mirror.url) == target_canon
                    })
                    .cloned()
                    .ok_or(DownloadError::NotFound)?;
                if crate::mirrors::canonical_mirror_url(&item.video.url) == target_canon {
                    return Ok(item.clone());
                }
                target.url
            };
            if let Some(running) = state.running.get_mut(&id) {
                running.end_request = Some(EndRequest::SwitchMirror(target_url));
                running.cancel.cancel();
                let item = find(&mut state.items, id)?;
                return Ok(item.clone());
            }
            let item = find(&mut state.items, id)?;
            remove_folder(&temp_folder(item));
            lock(&self.direct_runtime).remove(&id);
            apply_mirror_switch(item, &target_url);
            self.store.update(item)?;
            item.clone()
        };
        self.schedule();
        Ok(updated)
    }

    /// Switches a queue item to the next highest-ranked untried (or ready) alternate mirror.
    pub fn try_next_mirror(&self, id: i64) -> Result<QueueItem, DownloadError> {
        let next_url = {
            let state = lock(&self.state);
            let item = state
                .items
                .iter()
                .find(|item| item.id == id)
                .ok_or(DownloadError::NotFound)?;
            if item.state == QueueState::Done {
                return Err(DownloadError::WrongState);
            }
            crate::mirrors::next_untried_mirror(&item.mirrors, &item.video.url)
                .map(|mirror| mirror.url.clone())
                .ok_or(DownloadError::NotFound)?
        };
        self.switch_mirror(id, &next_url)
    }

    /// Refreshes the download URL (and optional in-memory headers) of a paused or failed direct HTTP or single-file
    /// host download after verifying HTTP Range support and an exact byte-size match. Preserves partial bytes on disk
    /// and records the previous URL as a history alias upon completion.
    pub fn relink(&self, id: i64, options: RelinkOptions) -> Result<QueueItem, DownloadError> {
        let context = {
            let state = lock(&self.state);
            let item = state
                .items
                .iter()
                .find(|item| item.id == id)
                .ok_or(DownloadError::NotFound)?;
            if !matches!(item.state, QueueState::Stopped | QueueState::Failed) {
                return Err(DownloadError::WrongState);
            }
            if !relink::is_eligible(item) {
                return Err(DownloadError::RelinkUnsupported);
            }
            let expected_size =
                relink::expected_size(item).ok_or(DownloadError::RelinkSizeUnknown)?;
            let old_url = item
                .direct
                .as_ref()
                .map(|direct| direct.download_url.clone())
                .unwrap_or_else(|| item.video.url.clone());
            let old_browser = item
                .direct
                .as_ref()
                .and_then(|direct| direct.browser.clone());
            let old_store_id = item
                .direct
                .as_ref()
                .and_then(|direct| direct.store_id.clone())
                .or_else(|| {
                    item.cookie_source
                        .as_ref()
                        .and_then(|source| source.container.clone())
                });
            let settings = self.settings.get();
            let subject = RuleSubject {
                video: &item.video,
                preset: item.preset.as_ref(),
                file_types: &settings.file_types.0,
                known_size: Some(Some(expected_size)),
            };
            let rule_cookies =
                rules::cookies_from_rule(&settings.rules.list, &subject, item.rule_id.as_deref())
                    .map(|decided| decided.cookies_from);
            let (existing_headers, existing_preserve_headers) = lock(&self.direct_runtime)
                .get(&id)
                .map(|entry| (entry.headers.clone(), entry.preserve_headers))
                .unwrap_or_default();
            relink::ProbeContext {
                old_url,
                old_browser,
                old_store_id,
                expected_size,
                password: item.password.clone(),
                effective_cookie_source: item.cookie_source.clone().or(rule_cookies),
                existing_headers,
                existing_preserve_headers,
                browser_cookies: lock(&self.browser_cookies).as_ref().and_then(Weak::upgrade),
            }
        };

        let verified = relink::probe(&options, &context, &CancelToken::new())?;

        let updated = {
            let mut state = lock(&self.state);
            let item = find(&mut state.items, id)?;
            if !matches!(item.state, QueueState::Stopped | QueueState::Failed) {
                return Err(DownloadError::WrongState);
            }
            if !relink::is_eligible(item) {
                return Err(DownloadError::RelinkUnsupported);
            }

            let previous_failed_status = item
                .error
                .as_ref()
                .map(crate::mirrors::status_from_download_error);
            let previous_video_url = item.video.url.clone();
            let previous_direct_url = item
                .direct
                .as_ref()
                .map(|direct| direct.download_url.clone());

            if let Some((status, error_kind)) = previous_failed_status {
                crate::mirrors::set_mirror_status(
                    &mut item.mirrors,
                    &previous_video_url,
                    status,
                    Some(error_kind),
                );
            } else {
                crate::mirrors::ensure_mirror(
                    &mut item.mirrors,
                    crate::mirrors::mirror_from_video(
                        &item.video,
                        crate::mirrors::MirrorStatus::Untried,
                    ),
                );
            }

            let target_canon = match &verified {
                relink::VerifiedRelink::Direct { url, .. }
                | relink::VerifiedRelink::FileHost { url, .. } => {
                    crate::mirrors::canonical_mirror_url(url)
                }
            };
            if let Some(old_direct_url) = previous_direct_url {
                let sanitized_old = crate::mirrors::sanitize_url_for_storage(&old_direct_url);
                let old_canon = crate::mirrors::canonical_mirror_url(&sanitized_old);
                if !old_canon.is_empty()
                    && old_canon != crate::mirrors::canonical_mirror_url(&previous_video_url)
                    && old_canon != target_canon
                {
                    let (status, error_kind) = previous_failed_status
                        .unwrap_or((crate::mirrors::MirrorStatus::Untried, "expired"));
                    crate::mirrors::ensure_mirror(
                        &mut item.mirrors,
                        crate::mirrors::MirrorEntry {
                            host_name: crate::mirrors::display_host_name(&sanitized_old, None),
                            url: sanitized_old,
                            status,
                            kind: crate::mirrors::MirrorKind::Mirror,
                            error_kind: Some(error_kind.to_owned()),
                            site: None,
                            video_id: None,
                            checksum: None,
                        },
                    );
                }
            }

            match verified {
                relink::VerifiedRelink::Direct {
                    url,
                    size,
                    headers,
                    preserve_headers,
                    same_origin,
                } => {
                    let file_name = item
                        .direct
                        .as_ref()
                        .map(|direct| direct.file_name.clone())
                        .unwrap_or_else(|| item.video.title.clone());
                    let prev_from_browser = item
                        .video
                        .direct
                        .as_ref()
                        .is_some_and(|direct| direct.from_browser);
                    let prev_page = item
                        .video
                        .direct
                        .as_ref()
                        .and_then(|direct| direct.page.clone());
                    let browser = same_origin
                        .then(|| {
                            item.direct
                                .as_ref()
                                .and_then(|direct| direct.browser.clone())
                        })
                        .flatten();
                    let store_id = same_origin
                        .then(|| {
                            item.direct
                                .as_ref()
                                .and_then(|direct| direct.store_id.clone())
                        })
                        .flatten();

                    let sanitized_url = crate::mirrors::sanitize_url_for_storage(&url);
                    let host_name = crate::mirrors::normalized_host(&sanitized_url)
                        .unwrap_or_else(|| item.video.site_name.clone());
                    item.video.url = sanitized_url.clone();
                    item.video.site_name = host_name.clone();
                    item.video.site = host_name;
                    item.video.video_id = direct_video_id(&sanitized_url, &file_name);
                    item.video.files = Some(crate::metadata::FileContents {
                        count: 1,
                        bytes: size,
                    });
                    item.video.shared_files.clear();
                    item.video.direct = Some(DirectDetails {
                        from_browser: prev_from_browser,
                        page: prev_page,
                        size_unknown: false,
                        store_id: store_id.clone(),
                        ..DirectDetails::default()
                    });
                    // The link its page has stays the one it was taken from.
                    let followed_link = item
                        .direct
                        .as_ref()
                        .filter(|direct| direct.browser.is_some())
                        .map(|direct| direct.link().to_owned());
                    item.direct = Some(DirectFile {
                        download_url: url,
                        file_name,
                        expected_size: Some(size),
                        browser,
                        store_id,
                        followed_link,
                    });
                    let mut runtime = lock(&self.direct_runtime);
                    if headers.is_empty() {
                        runtime.remove(&id);
                    } else {
                        runtime.insert(
                            id,
                            DirectRuntime {
                                headers,
                                opened: None,
                                opened_total: Some(size),
                                preserve_headers,
                            },
                        );
                    }
                }
                relink::VerifiedRelink::FileHost {
                    url,
                    site,
                    site_name,
                    video_id,
                    size,
                } => {
                    item.video.url = crate::mirrors::sanitize_url_for_storage(&url);
                    item.video.site = site;
                    item.video.site_name = site_name;
                    item.video.video_id = video_id;
                    item.video.files = Some(crate::metadata::FileContents {
                        count: 1,
                        bytes: size,
                    });
                    item.video.shared_files.clear();
                    item.video.direct = None;
                    item.direct = None;
                    lock(&self.direct_runtime).remove(&id);
                }
            }

            item.state = QueueState::Waiting;
            item.error = None;
            item.recovery = Recovery::default();
            item.caught_links.clear();
            item.previous_download = None;
            self.store.update(item)?;
            item.clone()
        };
        self.schedule();
        Ok(updated)
    }

    pub fn running_count(&self) -> usize {
        lock(&self.state).running.len()
    }

    /// Adds a video with a preset, to download when there's room.
    pub fn add(
        &self,
        video: VideoInfo,
        preset_id: &str,
        overwrite: bool,
    ) -> Result<QueueItem, DownloadError> {
        self.add_in(video, preset_id, overwrite, None, None, None)
    }

    /// `add`, into `folder` when one was picked for it instead of the one the rules give, with the rule picked for it
    /// (`rule_id`) deciding what it sets before any other, and the `password` that opened its link.
    pub fn add_in(
        &self,
        video: VideoInfo,
        preset_id: &str,
        overwrite: bool,
        folder: Option<String>,
        rule_id: Option<String>,
        password: Option<Password>,
    ) -> Result<QueueItem, DownloadError> {
        self.add_in_with_name(video, preset_id, overwrite, folder, rule_id, password, None)
    }

    /// `add_in` forwarding an optional custom name chosen while Pending.
    #[expect(
        clippy::too_many_arguments,
        reason = "add_in choices plus optional custom_name from Pending"
    )]
    pub fn add_in_with_name(
        &self,
        video: VideoInfo,
        preset_id: &str,
        overwrite: bool,
        folder: Option<String>,
        rule_id: Option<String>,
        password: Option<Password>,
        custom_name: Option<String>,
    ) -> Result<QueueItem, DownloadError> {
        self.add_in_with_name_and_headers(
            video,
            preset_id,
            overwrite,
            folder,
            rule_id,
            password,
            custom_name,
            Vec::new(),
        )
    }

    /// `add_in_with_name` keeping in-memory request headers (`Cookie`, `Referer`, …) for browser-detected HLS/DASH
    /// streams so yt-dlp receives them without persisting secrets to SQLite.
    #[expect(
        clippy::too_many_arguments,
        reason = "add_in_with_name choices plus in-memory browser stream headers"
    )]
    pub fn add_in_with_name_and_headers(
        &self,
        video: VideoInfo,
        preset_id: &str,
        overwrite: bool,
        folder: Option<String>,
        rule_id: Option<String>,
        password: Option<Password>,
        custom_name: Option<String>,
        headers: Vec<SentHeader>,
    ) -> Result<QueueItem, DownloadError> {
        self.add_video_with(
            video,
            preset_id,
            overwrite,
            QueueAddOptions {
                folder,
                rule_id,
                password,
                source: None,
                custom_name,
                package_id: None,
                cookie_source: None,
                headers,
                custom_preset: None,
                mirrors: Vec::new(),
                clip_range: None,
                exact_cut: false,
            },
        )
    }

    /// Adds a video using a one-off `QualitySelection` (`TSUN-113`), inheriting non-format defaults from `preset_id`.
    pub fn add_video_with_quality(
        &self,
        video: VideoInfo,
        preset_id: &str,
        quality: crate::formats::QualitySelection,
        overwrite: bool,
        mut options: QueueAddOptions,
    ) -> Result<QueueItem, DownloadError> {
        let base = self.presets.get(preset_id);
        let custom_preset = quality
            .to_one_off_preset(base.as_ref())
            .map_err(|error| DownloadError::Preset { error })?;
        options.custom_preset = Some(custom_preset);
        if options.clip_range.is_none() {
            options.clip_range = quality.clip_range;
            options.exact_cut = quality.exact_cut;
        }
        self.add_video_with(video, preset_id, overwrite, options)
    }

    /// Adds a video with a preset and full `QueueAddOptions` (including `package_id` and browser `headers`).
    pub fn add_video_with(
        &self,
        video: VideoInfo,
        preset_id: &str,
        overwrite: bool,
        mut options: QueueAddOptions,
    ) -> Result<QueueItem, DownloadError> {
        let headers = std::mem::take(&mut options.headers);
        let item = self.insert_video(video, preset_id, overwrite, options)?;
        if !headers.is_empty() {
            lock(&self.direct_runtime).insert(
                item.id,
                DirectRuntime {
                    headers,
                    opened: None,
                    opened_total: None,
                    preserve_headers: false,
                },
            );
        }
        self.schedule();
        Ok(item)
    }

    /// Saves a video with a preset in the queue, waiting, for `add` or `add_many` to start.
    fn insert_video(
        &self,
        mut video: VideoInfo,
        preset_id: &str,
        overwrite: bool,
        choices: QueueAddOptions,
    ) -> Result<QueueItem, DownloadError> {
        let QueueAddOptions {
            folder: chosen,
            rule_id,
            password,
            source,
            custom_name,
            package_id,
            cookie_source,
            custom_preset,
            mirrors,
            clip_range,
            exact_cut,
            ..
        } = choices;
        let clip_range = clip_range.and_then(|clip| clip.normalized(video.duration_seconds));
        let exact_cut = clip_range.is_some() && exact_cut;
        let cookie_source = cookie_source.and_then(CookieSource::normalized);
        let preset = match custom_preset {
            Some(preset) => preset,
            None => self.presets.get(preset_id).ok_or(DownloadError::Preset {
                error: PresetError::NotFound,
            })?,
        };
        if preset.is_ask() {
            return Err(DownloadError::Preset {
                error: PresetError::NeedsQualityChoice,
            });
        }
        preset
            .validate()
            .map_err(|error| DownloadError::Preset { error })?;
        if let Some(folded) = self.fold_mirror_for_video(&video, &mirrors)? {
            self.listener.mirror_folded(&folded);
            let existing = lock(&self.state)
                .items
                .iter()
                .find(|item| item.id == folded.target_id)
                .cloned();
            if let Some(existing) = existing {
                return Ok(existing);
            }
        }
        if self.contains(&video.site, &video.video_id) {
            return Err(DownloadError::AlreadyQueued);
        }
        let original_title = custom_name.as_ref().map(|_| video.title.clone());
        if let Some(name) = &custom_name {
            video.title = name.clone();
        }
        let (folder, folder_chosen, folder_from, package_id) = self.resolve_destination(
            chosen,
            package_id,
            &video,
            Some(&preset),
            rule_id.as_deref(),
        )?;
        let file_name = None;
        let password = self.password_for(&video, password);
        let mut mirrors = mirrors;
        if !mirrors.is_empty() {
            crate::mirrors::ensure_mirror(
                &mut mirrors,
                crate::mirrors::mirror_from_video(&video, crate::mirrors::MirrorStatus::Ready),
            );
        }
        let mut item = QueueItem {
            id: 0,
            folder,
            folder_chosen,
            rule_id,
            folder_from,
            source,
            file_name,
            custom_name,
            original_title,
            move_when_done: None,
            password,
            video,
            preset: Some(preset),
            state: QueueState::Waiting,
            overwrite,
            added_at: seconds_since_epoch(),
            result: None,
            error: None,
            progress: None,
            hold: None,
            recovery: Recovery::default(),
            caught_links: Vec::new(),
            unpack_files: None,
            archive_password: None,
            direct: None,
            previous_download: None,
            package_id,
            cookie_source,
            mirrors,
            clip_range,
            exact_cut,
        };
        item.id = self.store.insert(&item)?;
        cache_preview(&item.video);
        log_added(&item);
        lock(&self.state).items.push(item.clone());
        Ok(item)
    }

    /// Adds a post of images (a video whose `post` is set, from gallery-dl) or a file host's link (`files` set), to
    /// download all its files into the folder the rules give it (a post's by default the site's folder in the
    /// download folder). Files already there are skipped, so adding it again only fetches what's missing.
    pub fn add_post(&self, video: VideoInfo) -> Result<QueueItem, DownloadError> {
        self.add_post_in(video, None, None, None)
    }

    /// `add_post`, into `folder` when one was picked for it instead of the one the rules give, with the rule picked for
    /// it (`rule_id`) deciding what it sets before any other, and the `password` that opened its link.
    pub fn add_post_in(
        &self,
        video: VideoInfo,
        folder: Option<String>,
        rule_id: Option<String>,
        password: Option<Password>,
    ) -> Result<QueueItem, DownloadError> {
        self.add_post_in_with_name(video, folder, rule_id, password, None)
    }

    /// `add_post_in` forwarding an optional custom name chosen while Pending.
    pub fn add_post_in_with_name(
        &self,
        video: VideoInfo,
        folder: Option<String>,
        rule_id: Option<String>,
        password: Option<Password>,
        custom_name: Option<String>,
    ) -> Result<QueueItem, DownloadError> {
        self.add_post_with(
            video,
            QueueAddOptions {
                folder,
                rule_id,
                password,
                source: None,
                custom_name,
                package_id: None,
                cookie_source: None,
                headers: Vec::new(),
                custom_preset: None,
                mirrors: Vec::new(),
                clip_range: None,
                exact_cut: false,
            },
        )
    }

    /// Adds a post of images or file host link using full `QueueAddOptions` (including `package_id`).
    pub fn add_post_with(
        &self,
        video: VideoInfo,
        options: QueueAddOptions,
    ) -> Result<QueueItem, DownloadError> {
        let item = self.insert_post(video, options)?;
        self.schedule();
        Ok(item)
    }

    /// Adds a browser-intercepted direct HTTP download from Pending (`Download Again`), keeping any in-memory browser
    /// headers alongside chosen folder, rule, or custom name while dispatching to `direct_runner`.
    pub fn add_direct_in_with_name(
        &self,
        video: VideoInfo,
        direct: DirectFile,
        headers: Vec<SentHeader>,
        folder: Option<String>,
        rule_id: Option<String>,
        custom_name: Option<String>,
    ) -> Result<QueueItem, DownloadError> {
        self.add_direct_with(
            video,
            direct,
            QueueAddOptions {
                folder,
                rule_id,
                password: None,
                source: None,
                custom_name,
                package_id: None,
                cookie_source: None,
                headers,
                custom_preset: None,
                mirrors: Vec::new(),
                clip_range: None,
                exact_cut: false,
            },
        )
    }

    /// Adds a direct HTTP download from Pending using full `QueueAddOptions` (including `package_id`).
    pub fn add_direct_with(
        &self,
        mut video: VideoInfo,
        direct: DirectFile,
        choices: QueueAddOptions,
    ) -> Result<QueueItem, DownloadError> {
        let QueueAddOptions {
            folder: chosen,
            rule_id,
            custom_name,
            package_id,
            cookie_source,
            headers,
            mirrors,
            ..
        } = choices;
        if let Some(folded) = self.fold_mirror_for_video(&video, &mirrors)? {
            self.listener.mirror_folded(&folded);
            let existing = lock(&self.state)
                .items
                .iter()
                .find(|item| item.id == folded.target_id)
                .cloned();
            if let Some(existing) = existing {
                return Ok(existing);
            }
        }
        if self.contains(&video.site, &video.video_id) {
            return Err(DownloadError::AlreadyQueued);
        }
        let cookie_source = cookie_source
            .and_then(CookieSource::normalized)
            .or_else(|| {
                direct_cookie_source(direct.browser.as_deref(), direct.store_id.as_deref())
            });
        let original_title = custom_name.as_ref().map(|_| video.title.clone());
        if let Some(name) = &custom_name {
            video.title = name.clone();
        }
        let (folder, folder_chosen, folder_from, package_id) =
            self.resolve_destination(chosen, package_id, &video, None, rule_id.as_deref())?;
        let file_name = self.rule_file_name(&video, rule_id.as_deref());
        let expected_size = direct.expected_size;
        let mut mirrors = mirrors;
        if !mirrors.is_empty() {
            crate::mirrors::ensure_mirror(
                &mut mirrors,
                crate::mirrors::mirror_from_video(&video, crate::mirrors::MirrorStatus::Ready),
            );
        }
        let mut item = QueueItem {
            id: 0,
            folder,
            folder_chosen,
            rule_id,
            folder_from,
            source: None,
            file_name,
            custom_name,
            original_title,
            move_when_done: None,
            password: None,
            video,
            preset: None,
            state: QueueState::Waiting,
            overwrite: false,
            added_at: seconds_since_epoch(),
            result: None,
            error: None,
            progress: None,
            hold: None,
            recovery: Recovery::default(),
            caught_links: Vec::new(),
            unpack_files: None,
            archive_password: None,
            direct: Some(direct),
            previous_download: None,
            package_id,
            cookie_source,
            mirrors,
            clip_range: None,
            exact_cut: false,
        };
        item.id = self.store.insert(&item)?;
        cache_preview(&item.video);
        log_added(&item);
        if !headers.is_empty() {
            lock(&self.direct_runtime).insert(
                item.id,
                DirectRuntime {
                    headers,
                    opened: None,
                    opened_total: expected_size,
                    preserve_headers: false,
                },
            );
        }
        lock(&self.state).items.push(item.clone());
        self.schedule();
        Ok(item)
    }

    /// Adds several downloads at once, such as those picked from a channel (its `source`), each as `add` (with a
    /// preset) or `add_post` (without) would, then starts what can start: the UI hears of the change once rather than
    /// once each. One already in the queue is skipped, keeping the source it was added from. How many were added; the
    /// first error is returned once every other one is in.
    pub fn add_many(
        &self,
        picks: Vec<QueuePick>,
        source: Option<QueueSource>,
    ) -> Result<usize, DownloadError> {
        self.add_many_with(picks, source, None)
    }

    /// `add_many` optionally assigning all inserted downloads to `package_id`.
    pub fn add_many_with(
        &self,
        picks: Vec<QueuePick>,
        mut source: Option<QueueSource>,
        package_id: Option<i64>,
    ) -> Result<usize, DownloadError> {
        if let Some(src) = &mut source {
            src.cookie_source = src.cookie_source.take().and_then(CookieSource::normalized);
        }
        let cookie_source = source.as_ref().and_then(|src| src.cookie_source.clone());
        let watched_folder_template = if package_id.is_none() {
            source
                .as_ref()
                .and_then(|src| self.source_choices.folder_template(src))
        } else {
            None
        };
        let watched_preset_id = source
            .as_ref()
            .and_then(|src| self.source_choices.preset_id(src))
            .filter(|id| self.presets.get(id).is_some());
        let watched_folder = watched_folder_template.map(|template| {
            let settings = self.settings.get();
            let download_folder = settings.downloads.resolved_folder();
            (template, settings, download_folder)
        });
        let mut added = 0;
        let mut first_error = None;
        for QueuePick {
            video,
            preset_id,
            overwrite,
            folder,
            quality,
            clip_range,
            exact_cut,
        } in picks
        {
            let effective_preset_id = if video.post.is_none() && video.files.is_none() {
                preset_id.or_else(|| watched_preset_id.clone())
            } else {
                preset_id
            };
            let base_preset = effective_preset_id
                .as_deref()
                .and_then(|id| self.presets.get(id));
            let custom_preset = match quality {
                Some(ref quality) if video.post.is_none() && video.files.is_none() => {
                    match quality.to_one_off_preset(base_preset.as_ref()) {
                        Ok(preset) => Some(preset),
                        Err(error) => {
                            first_error.get_or_insert(DownloadError::Preset { error });
                            continue;
                        }
                    }
                }
                _ => None,
            };
            let effective_folder = folder.or_else(|| {
                let (template, settings, download_folder) = watched_folder.as_ref()?;
                let preset = custom_preset.as_ref().or(base_preset.as_ref());
                Some(crate::watched::fill_folder_template(
                    template,
                    &video,
                    preset,
                    &settings.file_types,
                    download_folder,
                ))
            });
            let clip_range = clip_range.or_else(|| quality.as_ref().and_then(|q| q.clip_range));
            let exact_cut = exact_cut || quality.as_ref().is_some_and(|q| q.exact_cut);
            let choices = QueueAddOptions {
                folder: effective_folder,
                source: source.clone(),
                package_id,
                cookie_source: cookie_source.clone(),
                custom_preset,
                clip_range,
                exact_cut,
                ..QueueAddOptions::default()
            };
            let inserted = match effective_preset_id {
                Some(preset_id) => self.insert_video(video, &preset_id, overwrite, choices),
                None => self.insert_post(video, choices),
            };
            match inserted {
                Ok(_) => added += 1,
                Err(DownloadError::AlreadyQueued) => {}
                Err(error) => {
                    first_error.get_or_insert(error);
                }
            }
        }
        if added > 0 {
            self.schedule();
        }
        first_error.map_or(Ok(added), Err)
    }

    /// Saves a post or a file host's link in the queue, waiting, for `add_post` or `add_many` to start.
    fn insert_post(
        &self,
        mut video: VideoInfo,
        choices: QueueAddOptions,
    ) -> Result<QueueItem, DownloadError> {
        let QueueAddOptions {
            folder: chosen,
            rule_id,
            password,
            source,
            custom_name,
            package_id,
            cookie_source,
            mirrors,
            ..
        } = choices;
        let cookie_source = cookie_source.and_then(CookieSource::normalized);
        if video.post.is_none() && video.files.is_none() {
            return Err(DownloadError::WrongState);
        }
        // A post's or a shared folder's files can be unticked (`PostFile::picked`, `SharedFile::picked`), but not all
        // of them.
        if (!video.post_files.is_empty() && !video.post_files.iter().any(|file| file.picked))
            || (!video.shared_files.is_empty()
                && !video.shared_files.iter().any(|file| file.picked))
        {
            return Err(DownloadError::NothingPicked);
        }
        // The Download button's own link, pasted or copied, for a download that waits for its check.
        if let Some(item) = self.pass_check_with(&video.url) {
            return Ok(item);
        }
        if let Some(folded) = self.fold_mirror_for_video(&video, &mirrors)? {
            self.listener.mirror_folded(&folded);
            let existing = lock(&self.state)
                .items
                .iter()
                .find(|item| item.id == folded.target_id)
                .cloned();
            if let Some(existing) = existing {
                return Ok(existing);
            }
        }
        if self.contains(&video.site, &video.video_id) {
            return Err(DownloadError::AlreadyQueued);
        }
        let original_title = custom_name.as_ref().map(|_| video.title.clone());
        if let Some(name) = &custom_name {
            video.title = name.clone();
        }
        let (folder, folder_chosen, folder_from, package_id) =
            self.resolve_destination(chosen, package_id, &video, None, rule_id.as_deref())?;
        let file_name = self.rule_file_name(&video, rule_id.as_deref());
        let password = self.password_for(&video, password);
        let direct =
            (video.direct.is_some() && crate::hosts::Host::of(&video.url).is_none()).then(|| {
                DirectFile {
                    download_url: video.url.clone(),
                    file_name: video.title.clone(),
                    expected_size: video
                        .direct
                        .as_ref()
                        .and_then(|direct| direct.archive_size)
                        .or_else(|| {
                            video.files.as_ref().and_then(|files| {
                                (!video
                                    .direct
                                    .as_ref()
                                    .is_some_and(|direct| direct.size_unknown))
                                .then_some(files.bytes)
                            })
                        }),
                    browser: None,
                    store_id: None,
                    followed_link: None,
                }
            });
        let mut mirrors = mirrors;
        if !mirrors.is_empty() {
            crate::mirrors::ensure_mirror(
                &mut mirrors,
                crate::mirrors::mirror_from_video(&video, crate::mirrors::MirrorStatus::Ready),
            );
        }
        let mut item = QueueItem {
            id: 0,
            folder,
            folder_chosen,
            rule_id,
            folder_from,
            source,
            file_name,
            custom_name,
            original_title,
            move_when_done: None,
            password,
            video,
            preset: None,
            state: QueueState::Waiting,
            overwrite: false,
            added_at: seconds_since_epoch(),
            result: None,
            error: None,
            progress: None,
            hold: None,
            recovery: Recovery::default(),
            caught_links: Vec::new(),
            unpack_files: None,
            archive_password: None,
            direct,
            previous_download: None,
            package_id,
            cookie_source,
            mirrors,
            clip_range: None,
            exact_cut: false,
        };
        item.id = self.store.insert(&item)?;
        cache_preview(&item.video);
        log_added(&item);
        lock(&self.state).items.push(item.clone());
        Ok(item)
    }

    /// Connects the browser bridge as a live cookie provider for direct downloads that wait or resume.
    pub fn set_browser_cookies(&self, cookies: Weak<dyn BrowserCookies>) {
        *lock(&self.browser_cookies) = Some(cookies);
    }

    /// Whether a download waits for a browser to be open (`Hold::BrowserClosed`).
    pub fn waits_for_browser(&self) -> bool {
        lock(&self.state)
            .items
            .iter()
            .any(|item| item.state == QueueState::Waiting && item.recovery.browser_closed.is_some())
    }

    /// Wakes the downloads waiting for `browser` to be open (`Hold::BrowserClosed`), and those that don't say which.
    pub fn browser_connected(&self, browser: Option<&str>) {
        let mut woke = false;
        {
            let mut state = lock(&self.state);
            for item in &mut state.items {
                let waits_for_it = item.state == QueueState::Waiting
                    && item
                        .recovery
                        .browser_closed
                        .as_ref()
                        .is_some_and(|wanted| same_browser(wanted.as_deref(), browser));
                if waits_for_it {
                    item.recovery.browser_closed = None;
                    woke = true;
                }
            }
        }
        if woke {
            self.schedule();
        }
    }

    /// Accepts a browser download into Downloads (Take mode), routing it by Rules and streaming the already-opened
    /// probe response if it starts right away. Returns the queue item's ID.
    pub fn take_direct(&self, taken: TakenDirect) -> Result<i64, DownloadError> {
        self.take_direct_with(taken, QueueAddOptions::default())
    }

    /// `take_direct` with what was picked for its link in Pending. A download that waits here for the same file's check
    /// becomes this one, with what was picked for it.
    pub fn take_direct_with(
        &self,
        taken: TakenDirect,
        choices: QueueAddOptions,
    ) -> Result<i64, DownloadError> {
        let TakenDirect {
            offer,
            browser,
            size,
            response,
        } = taken;
        let waiting = self.waiting_for(&offer);
        let mut item = self.offered_item(&offer, browser, Some(size), choices, waiting.as_ref())?;
        self.insert_offered(&mut item, waiting)?;
        let runtime = DirectRuntime {
            headers: offer.headers,
            opened: response.map(|resp| Arc::new(OpenedStream::new(resp))),
            opened_total: Some(size),
            preserve_headers: false,
        };
        let id = item.id;
        lock(&self.direct_runtime).insert(id, runtime);
        self.show_offered(item);
        self.schedule();
        Ok(id)
    }

    /// The download that waits for a person to pass the check of the file a browser's download is.
    fn waiting_for(&self, offer: &crate::browser::Offer) -> Option<QueueItem> {
        let (host, file) = windowed::file_offered(offer)?;
        lock(&self.state)
            .items
            .iter()
            .find(|item| {
                item.direct.is_none()
                    && item.video.site == host.site()
                    && item.video.video_id == file
                    && matches!(
                        item.state,
                        QueueState::Waiting | QueueState::Stopped | QueueState::Failed
                    )
            })
            .cloned()
    }

    /// A browser's download as an item, not saved yet: with what was picked for the one it takes the place of
    /// (`waiting`), else with `choices`.
    fn offered_item(
        &self,
        offer: &crate::browser::Offer,
        browser: Option<String>,
        size: Option<u64>,
        choices: QueueAddOptions,
        waiting: Option<&QueueItem>,
    ) -> Result<QueueItem, DownloadError> {
        let choices = match waiting {
            Some(item) => QueueAddOptions {
                folder: item.folder_chosen.then(|| item.folder.clone()),
                rule_id: item.rule_id.clone(),
                source: item.source.clone(),
                custom_name: item.custom_name.clone(),
                package_id: item.package_id,
                mirrors: item.mirrors.clone(),
                ..QueueAddOptions::default()
            },
            None => choices,
        };
        let QueueAddOptions {
            folder: chosen,
            rule_id,
            source,
            custom_name,
            package_id,
            mirrors,
            ..
        } = choices;
        let mut video = video_for_direct(offer, size);
        let direct = DirectFile::offered(offer, &video.title, size, browser);
        let cookie_source =
            direct_cookie_source(direct.browser.as_deref(), direct.store_id.as_deref());
        let original_title = custom_name.as_ref().map(|_| video.title.clone());
        if let Some(name) = &custom_name {
            video.title.clone_from(name);
        }
        let (folder, folder_chosen, folder_from, package_id) =
            self.resolve_destination(chosen, package_id, &video, None, rule_id.as_deref())?;
        let file_name = self.rule_file_name(&video, rule_id.as_deref());
        Ok(QueueItem {
            id: waiting.map_or(0, |item| item.id),
            folder,
            folder_chosen,
            rule_id,
            folder_from,
            source,
            file_name,
            custom_name,
            original_title,
            move_when_done: None,
            password: None,
            video,
            preset: None,
            state: QueueState::Waiting,
            overwrite: false,
            added_at: waiting.map_or_else(seconds_since_epoch, |item| item.added_at),
            result: None,
            error: None,
            progress: None,
            hold: None,
            recovery: Recovery::default(),
            caught_links: Vec::new(),
            unpack_files: None,
            archive_password: None,
            direct: Some(direct),
            previous_download: None,
            package_id,
            cookie_source,
            mirrors,
            clip_range: None,
            exact_cut: false,
        })
    }

    /// Saves an item `offered_item` made, in the place of the one that waited for its file when there is one.
    fn insert_offered(
        &self,
        item: &mut QueueItem,
        waiting: Option<QueueItem>,
    ) -> Result<(), DownloadError> {
        if let Some(waited) = waiting {
            let position = self.store.take(waited.id)?;
            if let Err(error) = self.store.restore(item, position) {
                let _ = self.store.restore(&waited, position);
                return Err(error);
            }
            remove_folder(&temp_folder(&waited));
            // The check window stops the same file's download.
            if let Some(offered) = waited.recovery.offer {
                offered.refuse();
            }
        } else {
            item.id = self.store.insert(item)?;
        }
        cache_preview(&item.video);
        log_added(item);
        Ok(())
    }

    /// Lists an item `insert_offered` saved.
    fn show_offered(&self, item: QueueItem) {
        let mut state = lock(&self.state);
        match state.items.iter_mut().find(|known| known.id == item.id) {
            Some(waited) => *waited = item,
            None => state.items.push(item),
        }
    }

    /// Accepts a browser download that matched Downloaded Before: adds it as Paused with `previous_download` and keeps
    /// its headers in memory for immediate retry when the user chooses Download Again. Returns the new queue item's ID.
    pub fn take_direct_duplicate(
        &self,
        taken: TakenDirect,
        previous: PastDownload,
    ) -> Result<i64, DownloadError> {
        let TakenDirect {
            offer,
            browser,
            size,
            response,
        } = taken;
        drop(response);
        let expected_size = (size > 0 || offer.size.is_some()).then_some(size);
        let video = video_for_direct(&offer, expected_size);
        let chosen = self.chosen_folder(None);
        let folder_chosen = chosen.is_some();
        let (folder, folder_from) = match chosen {
            Some(folder) => (folder, None),
            None => self.folder_by_rules(&video, None, None),
        };
        let file_name = self.rule_file_name(&video, None);
        let direct = DirectFile::offered(&offer, &video.title, expected_size, browser);
        let cookie_source =
            direct_cookie_source(direct.browser.as_deref(), direct.store_id.as_deref());
        let mut item = QueueItem {
            id: 0,
            folder,
            folder_chosen,
            rule_id: None,
            folder_from,
            source: None,
            file_name,
            custom_name: None,
            original_title: None,
            move_when_done: None,
            password: None,
            video,
            preset: None,
            state: QueueState::Stopped,
            overwrite: false,
            added_at: seconds_since_epoch(),
            result: None,
            error: None,
            progress: None,
            hold: None,
            recovery: Recovery::default(),
            caught_links: Vec::new(),
            unpack_files: None,
            archive_password: None,
            direct: Some(direct),
            previous_download: Some(previous),
            package_id: None,
            cookie_source,
            mirrors: Vec::new(),
            clip_range: None,
            exact_cut: false,
        };
        item.id = self.store.insert(&item)?;
        cache_preview(&item.video);
        log_added(&item);
        lock(&self.direct_runtime).insert(
            item.id,
            DirectRuntime {
                headers: offer.headers,
                opened: None,
                opened_total: expected_size,
                preserve_headers: false,
            },
        );
        lock(&self.state).items.push(item.clone());
        self.notify();
        Ok(item.id)
    }

    /// Adopts a file the browser finished in Take mode: moves and renames it by Rules, unpacks archives if
    /// configured, records it in History and Downloads, and returns whether it was adopted.
    pub fn adopt_direct(&self, adopted: AdoptedDirect) -> Result<bool, DownloadError> {
        self.adopt_direct_with(adopted, QueueAddOptions::default())
    }

    /// `adopt_direct` with what was picked for its link in Pending, as `take_direct_with`.
    pub fn adopt_direct_with(
        &self,
        adopted: AdoptedDirect,
        choices: QueueAddOptions,
    ) -> Result<bool, DownloadError> {
        let AdoptedDirect {
            offer,
            browser,
            source_path,
            size,
        } = adopted;
        let actual_size = wait_for_finished_file(&source_path, size)?;
        let waiting = self.waiting_for(&offer);
        let mut item =
            self.offered_item(&offer, browser, actual_size, choices, waiting.as_ref())?;
        let destination = file_runner::destination_of(
            Path::new(&item.folder),
            Path::new(&item.video.title),
            item.file_name.as_deref(),
        );
        let moved_path = move_adopted_file(&source_path, &destination)?;

        let settings = self.settings.get();
        let options = &settings.downloads;
        let should_unpack = self.unpack_job(&item, &options.unpack).is_some()
            && !crate::unpack::sets_among(std::slice::from_ref(&moved_path)).is_empty();
        if should_unpack {
            item.unpack_files = Some(DownloadedFiles {
                settled: Vec::new(),
                archives: vec![moved_path],
                shared: Vec::new(),
            });
            self.insert_offered(&mut item, waiting)?;
            self.show_offered(item);
            self.schedule();
            return Ok(true);
        }

        let result = self.record(&item, std::slice::from_ref(&moved_path), &[], None)?;
        item.state = QueueState::Done;
        item.result = Some(result);
        self.insert_offered(&mut item, waiting)?;
        log_finished(&item, None, Duration::ZERO, 0);
        self.show_offered(item);
        self.notify();
        Ok(true)
    }

    /// Stops active downloads cleanly on app shutdown, persisting any frozen progress snapshots before exit.
    pub fn shut_down(&self) {
        let mut state = lock(&self.state);
        let contents = &mut *state;
        for item in &mut contents.items {
            if item.state == QueueState::Running {
                item.state = QueueState::Stopped;
                item.progress = item
                    .progress
                    .as_ref()
                    .and_then(DownloadProgress::paused_snapshot);
                let _ = self.store.update(item);
            }
        }
        for running in contents.running.values_mut() {
            if running.end_request.is_none() {
                running.end_request = Some(EndRequest::Stop);
            }
            running.cancel.cancel();
        }
    }

    /// Stops a running download, keeping its partial files, or holds a waiting one.
    pub fn stop(&self, id: i64) -> Result<(), DownloadError> {
        let mut state = lock(&self.state);
        if let Some(running) = state.running.get_mut(&id) {
            running.end_request = Some(EndRequest::Stop);
            running.cancel.cancel();
            return Ok(());
        }
        let item = find(&mut state.items, id)?;
        if item.state != QueueState::Waiting {
            return Err(DownloadError::WrongState);
        }
        item.state = QueueState::Stopped;
        let offered = item.recovery.offer.take();
        self.store.update(item)?;
        drop(state);
        // The check window stops the download it offered.
        if let Some(offered) = offered {
            offered.refuse();
        }
        self.notify();
        Ok(())
    }

    /// Pause All: Stop for every download running or waiting. The running ones end keeping their partial files, the
    /// waiting ones are held. One being cancelled is left to finish cancelling.
    pub fn stop_all(&self) -> Result<(), DownloadError> {
        self.stop_where(|_| true)
    }

    /// Pause All for some downloads only, such as those picked from one channel (a source's heading in the Queue).
    pub fn stop_these(&self, ids: &[i64]) -> Result<(), DownloadError> {
        self.stop_where(|id| ids.contains(&id))
    }

    /// Stop for every download `pick` takes by its ID that is running or waiting.
    fn stop_where(&self, pick: impl Fn(i64) -> bool) -> Result<(), DownloadError> {
        let mut state = lock(&self.state);
        let contents = &mut *state;
        let mut saved = Ok(());
        let mut offers = Vec::new();
        // The waiting ones first: a running one that ends meanwhile waits for this lock, then finds nothing to start.
        for item in contents
            .items
            .iter_mut()
            .filter(|item| item.state == QueueState::Waiting && pick(item.id))
        {
            item.state = QueueState::Stopped;
            offers.extend(item.recovery.offer.take());
            saved = saved.and(self.store.update(item));
        }
        for (_, running) in contents.running.iter_mut().filter(|(id, running)| {
            matches!(running.end_request, None | Some(EndRequest::Hold)) && pick(**id)
        }) {
            running.end_request = Some(EndRequest::Stop);
            running.cancel.cancel();
        }
        drop(state);
        for offered in offers {
            offered.refuse();
        }
        self.notify();
        saved
    }

    /// Puts a stopped download back in line.
    pub fn resume(&self, id: i64) -> Result<(), DownloadError> {
        self.requeue(id, QueueState::Stopped)
    }

    /// Resume All: Resume for every stopped download, which start in their order.
    pub fn resume_all(&self) -> Result<(), DownloadError> {
        self.requeue_where(QueueState::Stopped, |_| true)
    }

    /// Resume All for some downloads only, such as those picked from one channel.
    pub fn resume_these(&self, ids: &[i64]) -> Result<(), DownloadError> {
        self.requeue_where(QueueState::Stopped, |id| ids.contains(&id))
    }

    /// Whether Pause Everything paused the downloads (`pause`).
    pub fn paused(&self) -> bool {
        self.settings.get().paused.downloads
    }

    /// Pauses or resumes the downloads for Pause Everything (`pause`), saved at once. Paused, none starts: each running
    /// one goes back in line where it was, waiting with its partial files, and every waiting one shows `Hold::Paused`.
    /// Resumed, they start in their order, those that were running first. A download paused by hand stays paused
    /// either way.
    pub fn set_paused(&self, paused: bool) -> Result<(), DownloadError> {
        if self.paused() == paused {
            return Ok(());
        }
        self.settings
            .update(|settings| settings.paused.downloads = paused)
            .map_err(|error| DownloadError::Storage {
                detail: error.to_string(),
            })?;
        if paused {
            let mut state = lock(&self.state);
            for running in state
                .running
                .values_mut()
                .filter(|running| running.end_request.is_none())
            {
                running.end_request = Some(EndRequest::Hold);
                running.cancel.cancel();
            }
        }
        debug_log::write(
            Area::Downloads,
            format_args!(
                "downloads {} (Pause Everything)",
                if paused { "paused" } else { "resumed" }
            ),
        );
        self.schedule();
        Ok(())
    }

    /// Puts a failed download back in line. Its partial files are kept, so it continues where it failed.
    pub fn retry(&self, id: i64) -> Result<(), DownloadError> {
        self.requeue(id, QueueState::Failed)
    }

    /// Retry Failed: Retry for every failed download.
    pub fn retry_failed(&self) -> Result<(), DownloadError> {
        self.requeue_where(QueueState::Failed, |_| true)
    }

    /// Retry Failed for some downloads only, such as those picked from one channel.
    pub fn retry_these(&self, ids: &[i64]) -> Result<(), DownloadError> {
        self.requeue_where(QueueState::Failed, |id| ids.contains(&id))
    }

    fn requeue(&self, id: i64, from: QueueState) -> Result<(), DownloadError> {
        {
            let mut state = lock(&self.state);
            let item = find(&mut state.items, id)?;
            if item.state != from {
                return Err(DownloadError::WrongState);
            }
            if from == QueueState::Stopped {
                item.previous_download = None;
            }
            self.put_back_in_line(item)?;
        }
        self.schedule();
        Ok(())
    }

    /// Puts every download in the state `from` that `pick` takes by its ID back in line. Skips paused duplicate rows
    /// (`previous_download.is_some()`) on Resume All so only an explicit Download Again starts them.
    fn requeue_where(
        &self,
        from: QueueState,
        pick: impl Fn(i64) -> bool,
    ) -> Result<(), DownloadError> {
        let mut saved = Ok(());
        {
            let mut state = lock(&self.state);
            for item in state.items.iter_mut().filter(|item| {
                item.state == from && pick(item.id) && item.previous_download.is_none()
            }) {
                saved = saved.and(self.put_back_in_line(item));
            }
        }
        self.schedule();
        saved
    }

    /// Resume and Retry, for one download or all of them.
    fn put_back_in_line(&self, item: &mut QueueItem) -> Result<(), DownloadError> {
        debug_log::write(
            Area::Downloads,
            format_args!(
                "#{} {} back in line (Resume or Try Again)",
                item.id,
                log_target(item)
            ),
        );
        item.state = QueueState::Waiting;
        item.error = None;
        // A fresh start: the automatic retries begin again, and a wait they set is dropped.
        item.recovery = Recovery::default();
        self.store.update(item)
    }

    /// Download Next: moves a waiting download to the front of the line, so it starts before every other waiting one.
    /// The order is saved, so it holds through a restart.
    pub fn download_next(&self, id: i64) -> Result<(), DownloadError> {
        let mut state = lock(&self.state);
        let index = state
            .items
            .iter()
            .position(|item| item.id == id)
            .ok_or(DownloadError::NotFound)?;
        if state.items[index].state != QueueState::Waiting {
            return Err(DownloadError::WrongState);
        }
        self.store.move_to_front(id)?;
        let item = state.items.remove(index);
        state.items.insert(0, item);
        drop(state);
        self.notify();
        Ok(())
    }

    /// Saves a download in another folder, picked for it, or back in the one the rules give it (`None`). Only while it
    /// isn't running or done; its partial files, which sit in its folder, are deleted, so a stopped one starts over.
    /// Picking a concrete folder detaches it from any package.
    pub fn set_folder(&self, id: i64, folder: Option<String>) -> Result<QueueItem, DownloadError> {
        let chosen = self.chosen_folder(folder);
        let item = {
            let mut state = lock(&self.state);
            let item = state
                .items
                .iter_mut()
                .find(|item| item.id == id)
                .ok_or(DownloadError::NotFound)?;
            if !matches!(
                item.state,
                QueueState::Waiting | QueueState::Stopped | QueueState::Failed
            ) {
                return Err(DownloadError::WrongState);
            }
            let folder_chosen = chosen.is_some();
            let (folder, folder_from) = match chosen {
                Some(folder) => {
                    item.package_id = None;
                    (folder, None)
                }
                None => {
                    item.package_id = None;
                    self.folder_by_rules(&item.video, item.preset.as_ref(), item.rule_id.as_deref())
                }
            };
            if !folder.eq_ignore_ascii_case(&item.folder) {
                remove_folder(&temp_folder(item));
                // It starts over there, archives and all.
                item.unpack_files = None;
                item.progress = None;
            }
            item.folder = folder;
            item.move_when_done = None;
            item.folder_chosen = folder_chosen;
            item.folder_from = folder_from;
            self.store.set_folder(item)?;
            item.clone()
        };
        self.notify();
        self.schedule();
        Ok(item)
    }

    /// Assigns `package_id` (or removes from any package when `None`) for downloads in `ids`.
    /// Rejects a single target in `Running` (or `Done` when assigning); skips ineligible items in multi-item batches.
    pub fn set_packages(
        &self,
        ids: &[i64],
        package_id: Option<i64>,
    ) -> Result<usize, DownloadError> {
        let package = match package_id {
            Some(pkg_id) => {
                let pkg = self.packages.get(pkg_id)?.ok_or(PackageError::NotFound)?;
                self.packages.touch(pkg_id)?;
                Some(pkg)
            }
            None => None,
        };
        let id_set: HashSet<i64> = ids.iter().copied().collect();
        let single_target = ids.len() == 1;
        let updated = {
            let mut state = lock(&self.state);
            if single_target
                && let Some(only) = state.items.iter().find(|item| id_set.contains(&item.id))
            {
                let allowed = match package {
                    Some(_) => matches!(
                        only.state,
                        QueueState::Waiting | QueueState::Stopped | QueueState::Failed
                    ),
                    None => only.state != QueueState::Running,
                };
                if !allowed {
                    return Err(DownloadError::WrongState);
                }
            }
            let mut count = 0;
            let indices: Vec<usize> = state
                .items
                .iter()
                .enumerate()
                .filter(|(_, item)| id_set.contains(&item.id))
                .map(|(index, _)| index)
                .collect();
            for index in indices {
                let item = &mut state.items[index];
                match (&package, item.state) {
                    (Some(pkg), QueueState::Waiting | QueueState::Stopped | QueueState::Failed) => {
                        if !item.folder.eq_ignore_ascii_case(&pkg.folder) {
                            remove_folder(&temp_folder(item));
                            item.unpack_files = None;
                            item.progress = None;
                        }
                        item.folder.clone_from(&pkg.folder);
                        item.folder_chosen = false;
                        item.folder_from = Some(FolderFrom::Package {
                            id: pkg.id,
                            name: pkg.name.clone(),
                        });
                        item.package_id = Some(pkg.id);
                        item.move_when_done = None;
                        self.store.set_folder(item)?;
                        count += 1;
                    }
                    (None, QueueState::Waiting | QueueState::Stopped | QueueState::Failed) => {
                        let (folder, folder_from) = self.folder_by_rules(
                            &item.video,
                            item.preset.as_ref(),
                            item.rule_id.as_deref(),
                        );
                        if !item.folder.eq_ignore_ascii_case(&folder) {
                            remove_folder(&temp_folder(item));
                            item.unpack_files = None;
                            item.progress = None;
                        }
                        item.folder = folder;
                        item.folder_chosen = false;
                        item.folder_from = folder_from;
                        item.package_id = None;
                        item.move_when_done = None;
                        self.store.set_folder(item)?;
                        count += 1;
                    }
                    (None, QueueState::Done)
                        if item.package_id.is_some()
                            || matches!(item.folder_from, Some(FolderFrom::Package { .. })) =>
                    {
                        item.package_id = None;
                        if matches!(item.folder_from, Some(FolderFrom::Package { .. })) {
                            item.folder_from = None;
                        }
                        self.store.set_folder(item)?;
                        count += 1;
                    }
                    _ => {}
                }
            }
            count
        };
        if updated > 0 {
            self.notify();
            self.schedule();
        }
        Ok(updated)
    }

    /// Applies an edited `Package` across Downloads: updates Waiting/Stopped/Failed immediately, skips Running items
    /// without interrupting them, and optionally moves `Done` items' files on disk + History paths.
    pub fn apply_package_update(
        &self,
        pkg: &Package,
        folder_changed: bool,
        move_done_files: bool,
        updated_pending: u32,
    ) -> Result<PackageEditSummary, DownloadError> {
        let mut updated_queue = 0_u32;
        let mut skipped_running = 0_u32;
        let mut done_targets: Vec<(i64, i64, String)> = Vec::new();
        let mut changed = false;

        {
            let mut state = lock(&self.state);
            for item in &mut state.items {
                if item.package_id != Some(pkg.id) {
                    continue;
                }
                match item.state {
                    QueueState::Waiting | QueueState::Stopped | QueueState::Failed => {
                        if folder_changed && !item.folder.eq_ignore_ascii_case(&pkg.folder) {
                            remove_folder(&temp_folder(item));
                            item.unpack_files = None;
                            item.progress = None;
                        }
                        item.folder.clone_from(&pkg.folder);
                        item.folder_chosen = false;
                        item.folder_from = Some(FolderFrom::Package {
                            id: pkg.id,
                            name: pkg.name.clone(),
                        });
                        self.store.set_folder(item)?;
                        updated_queue += 1;
                        changed = true;
                    }
                    QueueState::Running => {
                        item.folder_from = Some(FolderFrom::Package {
                            id: pkg.id,
                            name: pkg.name.clone(),
                        });
                        self.store.set_folder(item)?;
                        if folder_changed {
                            skipped_running += 1;
                        }
                        changed = true;
                    }
                    QueueState::Done => {
                        item.folder_from = Some(FolderFrom::Package {
                            id: pkg.id,
                            name: pkg.name.clone(),
                        });
                        self.store.set_folder(item)?;
                        changed = true;
                        if folder_changed
                            && move_done_files
                            && let Some(result) = &item.result
                        {
                            done_targets.push((item.id, result.download_id, item.folder.clone()));
                        }
                    }
                }
            }
        }

        let mut moved_done = 0_u32;
        let mut missing_done = 0_u32;
        let mut failed_done = 0_u32;

        if folder_changed && move_done_files && !done_targets.is_empty() {
            let download_ids: Vec<i64> = done_targets
                .iter()
                .map(|(_, download_id, _)| *download_id)
                .collect();
            let base_folders: HashMap<i64, PathBuf> = done_targets
                .iter()
                .map(|(_, download_id, old_folder)| (*download_id, PathBuf::from(old_folder)))
                .collect();
            let (outcome, updated_paths) = self
                .history
                .move_download_files(&download_ids, Path::new(&pkg.folder), &base_folders)
                .map_err(|error| DownloadError::Storage {
                    detail: error.to_string(),
                })?;
            moved_done = outcome.moved;
            missing_done = outcome.missing;
            failed_done = outcome.failed.len() as u32;

            let mut state = lock(&self.state);
            for (item_id, download_id, _) in done_targets {
                let Some(new_path) = updated_paths.get(&download_id) else {
                    continue;
                };
                if let Some(item) = state.items.iter_mut().find(|item| item.id == item_id) {
                    item.folder.clone_from(&pkg.folder);
                    if let Some(result) = item.result.as_mut() {
                        result.file_path.clone_from(new_path);
                    }
                    self.store.set_folder(item)?;
                    self.store.update(item)?;
                    updated_queue += 1;
                    changed = true;
                }
            }
        }

        if changed {
            self.notify();
            if updated_queue > 0 {
                self.schedule();
            }
        }

        Ok(PackageEditSummary {
            package: pkg.clone(),
            updated_pending,
            updated_queue,
            skipped_running,
            moved_done,
            missing_done,
            failed_done,
        })
    }

    /// Detaches all queue items from `package_id` without deleting items or finished files on disk.
    /// Waiting/Stopped/Failed items revert to rule/default routing; Running/Done items clear only package association.
    pub fn dissolve_package(&self, package_id: i64) -> Result<usize, DownloadError> {
        let mut detached = 0;
        {
            let mut state = lock(&self.state);
            let indices: Vec<usize> = state
                .items
                .iter()
                .enumerate()
                .filter(|(_, item)| item.package_id == Some(package_id))
                .map(|(index, _)| index)
                .collect();
            for index in indices {
                let item = &mut state.items[index];
                match item.state {
                    QueueState::Waiting | QueueState::Stopped | QueueState::Failed => {
                        let (folder, folder_from) = self.folder_by_rules(
                            &item.video,
                            item.preset.as_ref(),
                            item.rule_id.as_deref(),
                        );
                        if !item.folder.eq_ignore_ascii_case(&folder) {
                            remove_folder(&temp_folder(item));
                            item.unpack_files = None;
                            item.progress = None;
                        }
                        item.folder = folder;
                        item.folder_chosen = false;
                        item.folder_from = folder_from;
                        item.package_id = None;
                    }
                    QueueState::Running | QueueState::Done => {
                        item.package_id = None;
                        if matches!(item.folder_from, Some(FolderFrom::Package { .. })) {
                            item.folder_from = None;
                        }
                    }
                }
                self.store.set_folder(item)?;
                detached += 1;
            }
        }
        if detached > 0 {
            self.notify();
            self.schedule();
        }
        Ok(detached)
    }

    /// Gives the downloads of a file still named after its link the name a browser shows for it (`page_names`).
    pub fn name_file(&self, named: &NamedFile) {
        let mut renamed = false;
        {
            let mut state = lock(&self.state);
            for item in &mut state.items {
                if item.custom_name.is_none()
                    && matches!(
                        item.state,
                        QueueState::Waiting | QueueState::Stopped | QueueState::Failed
                    )
                    && named.names(&item.video)
                {
                    self.name_after_file(item, Some(&named.name));
                    renamed = true;
                }
            }
        }
        if renamed {
            self.notify();
        }
    }

    /// Saves what's known of a download's file now, `name` included when there's one, and asks the rules again: they
    /// only had its link. One that runs keeps its folder.
    fn name_after_file(&self, item: &mut QueueItem, name: Option<&str>) {
        if let Some(name) = name {
            item.video.title = name.to_owned();
        }
        if item.state != QueueState::Running {
            item.file_name = self.rule_file_name(&item.video, item.rule_id.as_deref());
            if !item.folder_chosen && item.package_id.is_none() {
                let (folder, folder_from) = self.folder_by_rules(
                    &item.video,
                    item.preset.as_ref(),
                    item.rule_id.as_deref(),
                );
                if !item.folder.eq_ignore_ascii_case(&folder) {
                    remove_folder(&temp_folder(item));
                    item.progress = None;
                }
                item.folder = folder;
                item.folder_from = folder_from;
            }
        }
        if let Err(error) = self
            .store
            .update(item)
            .and_then(|()| self.store.set_folder(item))
        {
            debug_log::write(
                Area::Downloads,
                format_args!("#{} its file's name wasn't saved: {error:?}", item.id),
            );
        }
    }

    /// Renames a download, leaving it in its folder (`rename_following`).
    pub fn rename(&self, id: i64, new_name: &str) -> Result<QueueItem, DownloadError> {
        self.rename_following(id, new_name, false)
    }

    /// Where renaming a download to `new_name` would move it (`RenameMove`), or `None` when it stays: only a download
    /// that followed the defaults (the catch-all rule or the download folder, with no folder, package or rule picked
    /// for it), once its new name matches a rule of its own that gives another folder.
    pub fn rename_move(
        &self,
        id: i64,
        new_name: &str,
    ) -> Result<Option<RenameMove>, DownloadError> {
        let Ok(valid) = crate::rename::validate_name(new_name) else {
            return Ok(None);
        };
        let item = {
            let mut state = lock(&self.state);
            find(&mut state.items, id)?.clone()
        };
        Ok(self
            .rename_move_for(&item, &valid)
            .map(|(_, _, shown)| shown))
    }

    /// `rename_move`'s answer for `item`, with the folder and what gave it, to keep with the download.
    fn rename_move_for(
        &self,
        item: &QueueItem,
        new_name: &str,
    ) -> Option<(String, Option<FolderFrom>, RenameMove)> {
        let follows_defaults = match &item.folder_from {
            Some(FolderFrom::Rule { id }) => id == rules::CATCH_ALL_RULE_ID,
            Some(FolderFrom::DownloadFolder) => true,
            _ => false,
        };
        if item.folder_chosen
            || item.package_id.is_some()
            || item.rule_id.is_some()
            || !follows_defaults
        {
            return None;
        }
        let mut renamed = item.video.clone();
        renamed.title = new_name.to_owned();
        let (folder, from) = self.folder_by_rules(&renamed, item.preset.as_ref(), None);
        let Some(FolderFrom::Rule { id: rule_id }) = &from else {
            return None;
        };
        if rule_id == rules::CATCH_ALL_RULE_ID || folder.eq_ignore_ascii_case(&item.folder) {
            return None;
        }
        let rule_name = self
            .settings
            .get()
            .rules
            .list
            .iter()
            .find(|rule| &rule.id == rule_id)?
            .name
            .clone();
        let shown = RenameMove {
            folder: folder.clone(),
            rule_name,
        };
        Some((folder, from, shown))
    }

    /// Renames a download: updates its custom name immediately for Waiting/Stopped/Failed/Running items (applied on
    /// completion when Running), or renames files on disk and in History when Done. With `follow_rules`, a download
    /// `rename_move` would move goes to its new rule's folder too: one not running starts over there, a done one's
    /// files move, and a running one's move once it's done (`QueueItem::move_when_done`).
    pub fn rename_following(
        &self,
        id: i64,
        new_name: &str,
        follow_rules: bool,
    ) -> Result<QueueItem, DownloadError> {
        let valid = crate::rename::validate_name(new_name)
            .map_err(|detail| DownloadError::InvalidName { detail })?;
        let snapshot = {
            let mut state = lock(&self.state);
            find(&mut state.items, id)?.clone()
        };
        let moving = if follow_rules {
            self.rename_move_for(&snapshot, &valid)
        } else {
            None
        };
        let (done_id, known_folder) = {
            let mut state = lock(&self.state);
            let item = find(&mut state.items, id)?;
            match item.state {
                QueueState::Waiting
                | QueueState::Stopped
                | QueueState::Failed
                | QueueState::Running => {
                    if item.original_title.is_none() {
                        item.original_title = Some(item.video.title.clone());
                    }
                    // The same name again changes nothing: a move already planned for it stays.
                    if item.custom_name.as_ref() != Some(&valid) {
                        item.move_when_done = None;
                    }
                    item.custom_name = Some(valid.clone());
                    item.video.title = valid;
                    let moved = match &moving {
                        Some((folder, from, _)) if item.state != QueueState::Running => {
                            // It starts over there, archives and all, as when its folder is changed.
                            remove_folder(&temp_folder(item));
                            item.unpack_files = None;
                            item.progress = None;
                            item.folder = folder.clone();
                            item.folder_from = from.clone();
                            item.move_when_done = None;
                            true
                        }
                        Some((folder, from, _)) => {
                            item.move_when_done = Some(PlannedMove {
                                folder: folder.clone(),
                                folder_from: from.clone(),
                            });
                            false
                        }
                        None => false,
                    };
                    self.store.update(item)?;
                    if moved {
                        self.store.set_folder(item)?;
                    }
                    let updated = item.clone();
                    drop(state);
                    self.notify();
                    if moved {
                        self.schedule();
                    }
                    return Ok(updated);
                }
                QueueState::Done => {
                    let result = item.result.as_ref().ok_or(DownloadError::NoFile)?;
                    (result.download_id, PathBuf::from(&item.folder))
                }
            }
        };
        let new_primary = self
            .history
            .rename_download(done_id, &valid, Some(&known_folder))
            .map_err(|error| match error {
                HistoryError::InvalidName { detail } => DownloadError::InvalidName { detail },
                HistoryError::NameTaken { path } => DownloadError::NameTaken { path },
                HistoryError::NotFound => DownloadError::NotFound,
                HistoryError::FileMissing { path } => DownloadError::Folder {
                    path,
                    detail: "download file is missing".to_owned(),
                },
                HistoryError::RenameFailed { path, detail } => {
                    DownloadError::Folder { path, detail }
                }
                HistoryError::Database { detail }
                | HistoryError::Archive { detail }
                | HistoryError::OpenFailed { detail }
                | HistoryError::ExportFailed { detail } => DownloadError::Storage { detail },
                HistoryError::NewerVersion { .. } | HistoryError::NotLocated { .. } => {
                    DownloadError::Storage {
                        detail: error.to_string(),
                    }
                }
            })?;
        let updated = {
            let mut state = lock(&self.state);
            let item = find(&mut state.items, id)?;
            if item.original_title.is_none() {
                item.original_title = Some(item.video.title.clone());
            }
            item.custom_name = Some(valid.clone());
            item.video.title = valid;
            if let Some(result) = item.result.as_mut() {
                result.file_path = new_primary;
            }
            self.store.update(item)?;
            item.clone()
        };
        let updated = match moving {
            Some((folder, from, _)) => {
                self.move_done_files(updated.id, done_id, &known_folder, folder, from)?
            }
            None => updated,
        };
        self.notify();
        Ok(updated)
    }

    /// Moves a done download's files, renamed just before, into the folder its new name's rule gives, and keeps the new
    /// place with it and in the history. When some can't be moved (one is open elsewhere), it stays in its folder,
    /// with the paths of those that did move, and the error says why.
    fn move_done_files(
        &self,
        id: i64,
        download_id: i64,
        from_folder: &Path,
        folder: String,
        folder_from: Option<FolderFrom>,
    ) -> Result<QueueItem, DownloadError> {
        let bases = HashMap::from([(download_id, from_folder.to_path_buf())]);
        let (outcome, primaries) = self
            .history
            .move_download_files(&[download_id], Path::new(&folder), &bases)
            .map_err(|error| DownloadError::Folder {
                path: folder.clone(),
                detail: error.to_string(),
            })?;
        let mut state = lock(&self.state);
        let entry = find(&mut state.items, id)?;
        if outcome.failed.is_empty() {
            entry.folder = folder;
            entry.folder_from = folder_from;
        }
        if let (Some(result), Some(primary)) = (entry.result.as_mut(), primaries.get(&download_id))
        {
            result.file_path = primary.clone();
        }
        self.store.update(entry)?;
        self.store.set_folder(entry)?;
        match outcome.failed.into_iter().next() {
            Some(failed) => Err(DownloadError::Folder {
                path: failed.path,
                detail: failed.reason,
            }),
            None => Ok(entry.clone()),
        }
    }

    /// Synchronizes a finished queue item after its record was renamed from History.
    pub fn sync_renamed(&self, download_id: i64, new_title: &str, new_file_path: &str) {
        let mut changed = false;
        {
            let mut state = lock(&self.state);
            for item in &mut state.items {
                if item.state == QueueState::Done
                    && item
                        .result
                        .as_ref()
                        .is_some_and(|result| result.download_id == download_id)
                {
                    if item.original_title.is_none() {
                        item.original_title = Some(item.video.title.clone());
                    }
                    item.custom_name = Some(new_title.to_owned());
                    item.video.title = new_title.to_owned();
                    if let Some(result) = item.result.as_mut() {
                        result.file_path = new_file_path.to_owned();
                    }
                    let _ = self.store.update(item);
                    changed = true;
                }
            }
        }
        if changed {
            self.notify();
        }
    }

    /// A folder picked for a download, as a full path: one that isn't is inside the download folder. Blank means none.
    fn chosen_folder(&self, folder: Option<String>) -> Option<String> {
        let folder = folder?.trim().to_owned();
        if folder.is_empty() {
            return None;
        }
        let path = Path::new(&folder);
        Some(if path.is_absolute() {
            folder
        } else {
            self.settings
                .get()
                .downloads
                .resolved_folder()
                .join(path)
                .display()
                .to_string()
        })
    }

    /// What the tray's Pause All item would do now.
    pub fn whole_queue_action(&self) -> Option<WholeQueueAction> {
        WholeQueueAction::for_items(&lock(&self.state).items)
    }

    /// Removes a download that isn't done, deleting its partial files. A running one is ended first; its thread
    /// removes it once the process is gone and has let go of the files.
    pub fn cancel(&self, id: i64) -> Result<(), DownloadError> {
        let mut state = lock(&self.state);
        if let Some(running) = state.running.get_mut(&id) {
            running.end_request = Some(EndRequest::Cancel);
            running.cancel.cancel();
            return Ok(());
        }
        let item = find(&mut state.items, id)?;
        if item.state == QueueState::Done {
            return Err(DownloadError::WrongState);
        }
        let offered = item.recovery.offer.take();
        // The files go first, so once the item is gone, they are too.
        remove_folder(&temp_folder(item));
        state.items.retain(|item| item.id != id);
        lock(&self.direct_runtime).remove(&id);
        self.store.delete(id)?;
        drop(state);
        if let Some(offered) = offered {
            offered.refuse();
        }
        // Its partial files are gone: a download waiting for room may fit now.
        self.schedule();
        Ok(())
    }

    /// Cancel for each of these downloads that isn't done, such as those picked from one channel. The ones not running
    /// go at once, their partial files deleted, before the running ones are ended, so none of them starts meanwhile;
    /// each running one's thread removes it once its process is gone. One that can't be deleted from the saved queue
    /// still goes; the first error is the answer.
    pub fn cancel_these(&self, ids: &[i64]) -> Result<(), DownloadError> {
        let mut state = lock(&self.state);
        let contents = &mut *state;
        let mut first_error = None;
        let mut offers = Vec::new();
        let (mut cancelled, kept): (Vec<QueueItem>, Vec<QueueItem>) =
            std::mem::take(&mut contents.items)
                .into_iter()
                .partition(|item| {
                    ids.contains(&item.id)
                        && item.state != QueueState::Done
                        && !contents.running.contains_key(&item.id)
                });
        contents.items = kept;
        for item in &mut cancelled {
            offers.extend(item.recovery.offer.take());
            // The files go first, so once the item is gone, they are too.
            remove_folder(&temp_folder(item));
            lock(&self.direct_runtime).remove(&item.id);
            if let Err(error) = self.store.delete(item.id) {
                first_error.get_or_insert(error);
            }
        }
        for (_, running) in contents
            .running
            .iter_mut()
            .filter(|(id, _)| ids.contains(id))
        {
            running.end_request = Some(EndRequest::Cancel);
            running.cancel.cancel();
        }
        drop(state);
        for offered in offers {
            offered.refuse();
        }
        // Their partial files are gone: a download waiting for room may fit now.
        self.schedule();
        first_error.map_or(Ok(()), Err)
    }

    /// Removes the finished downloads from the queue. They stay in the history, and in the queue's memory until the
    /// next Clear Finished, so Undo can put them back (`restore_cleared`). How many were removed.
    pub fn clear_finished(&self) -> Result<usize, DownloadError> {
        self.clear_done(|_| true)
    }

    /// Clear Finished for some downloads only, such as those picked from one channel. How many were removed.
    pub fn clear_these(&self, ids: &[i64]) -> Result<usize, DownloadError> {
        self.clear_done(|item| ids.contains(&item.id))
    }

    /// Removes one finished download from the queue, as Clear Finished does for them all: it stays in the history,
    /// and Undo (`restore_cleared`) puts it back.
    pub fn remove_finished(&self, id: i64) -> Result<(), DownloadError> {
        {
            let mut state = lock(&self.state);
            if find(&mut state.items, id)?.state != QueueState::Done {
                return Err(DownloadError::WrongState);
            }
        }
        self.clear_done(|item| item.id == id).map(|_| ())
    }

    /// Removes the finished downloads `pick` takes, keeping them for Undo in place of the last ones removed.
    fn clear_done(&self, pick: impl Fn(&QueueItem) -> bool) -> Result<usize, DownloadError> {
        let mut state = lock(&self.state);
        let mut cleared = Vec::new();
        let mut kept = Vec::new();
        let mut first_error = None;
        for (index, item) in std::mem::take(&mut state.items).into_iter().enumerate() {
            if item.state != QueueState::Done || !pick(&item) {
                kept.push(item);
                continue;
            }
            match self.store.take(item.id) {
                Ok(position) => cleared.push(Cleared {
                    index,
                    position,
                    item,
                }),
                // Still saved, so it stays.
                Err(error) => {
                    first_error.get_or_insert(error);
                    kept.push(item);
                }
            }
        }
        state.items = kept;
        let count = cleared.len();
        state.cleared = cleared;
        drop(state);
        self.notify();
        first_error.map_or(Ok(count), Err)
    }

    /// Undo for the last Clear Finished: puts its downloads back where they were, with their IDs (so their logs
    /// follow) and their places in the queue's order, saved as before. One whose video is in the queue again by now
    /// stays out. How many came back; the first error is returned once every other download is back.
    pub fn restore_cleared(&self) -> Result<usize, DownloadError> {
        let mut restored = 0;
        let mut first_error = None;
        let mut state = lock(&self.state);
        // Each goes back to where it was, less the ones before it that stayed out.
        let mut left_out = 0;
        for Cleared {
            index,
            position,
            item,
        } in std::mem::take(&mut state.cleared)
        {
            let here_again = state.items.iter().any(|other| {
                other.video.site == item.video.site && other.video.video_id == item.video.video_id
            });
            if here_again {
                left_out += 1;
                continue;
            }
            if let Err(error) = self.store.restore(&item, position) {
                first_error.get_or_insert(error);
                left_out += 1;
                continue;
            }
            cache_preview(&item.video);
            let place = (index - left_out).min(state.items.len());
            state.items.insert(place, item);
            restored += 1;
        }
        drop(state);
        if restored > 0 {
            self.notify();
        }
        first_error.map_or(Ok(restored), Err)
    }

    /// The password a new download's link opens with: the one given, else the one the preview card's read opened it
    /// with (one Tsundoku knows, which the card never gets), else the one the history keeps for the video, so
    /// downloading it again never asks twice.
    fn password_for(&self, video: &VideoInfo, given: Option<Password>) -> Option<Password> {
        given
            .or_else(|| {
                self.passwords
                    .kept_for_download(&video.site, &video.video_id)
            })
            .or_else(|| {
                self.history
                    .password_for(&video.site, &video.video_id)
                    .ok()
                    .flatten()
            })
    }

    /// After a run found that the item's link needs a password it doesn't have, or that the one it had doesn't open:
    /// the passwords Tsundoku knows (`KnownPasswords::for_link`) are tried by themselves, a run each, and only once
    /// none is left does it wait for the person to enter one. One that failed is dropped, and no longer saved if it
    /// was the item's own. A password the person then enters and that fails asks again without trying them anew.
    fn try_next_password(&self, item: &mut QueueItem) {
        let failed = item.password.take();
        if failed.is_some() {
            let _ = self.store.set_password(item);
        }
        let tries = item.recovery.password_tries.get_or_insert_with(|| {
            PasswordTries::new(
                self.passwords
                    .for_link(&item.video.url)
                    .into_iter()
                    .filter(|password| Some(password) != failed.as_ref()),
            )
        });
        match tries.after_failure(failed.is_some()) {
            // Kept in memory until it opens the link: a run that finishes saves it.
            Ok(next) => item.password = Some(next),
            Err(asked) => item.recovery.needs_password = Some(asked),
        }
    }

    /// Enter Password, for a download that waits for one (`Hold::NeedsPassword`): it's kept with the download, saved,
    /// and the download starts with it. A wrong one has it wait for a password again.
    pub fn enter_password(&self, id: i64, password: Password) -> Result<(), DownloadError> {
        {
            let mut state = lock(&self.state);
            let item = find(&mut state.items, id)?;
            if item.state != QueueState::Waiting || item.recovery.needs_password.is_none() {
                return Err(DownloadError::WrongState);
            }
            item.password = Some(password);
            self.store.set_password(item)?;
            item.recovery.needs_password = None;
        }
        self.schedule();
        Ok(())
    }

    /// How a post's files, or a file host's one file, are named by the rules, the one `picked` for it first
    /// (`rules::file_name`).
    fn rule_file_name(&self, video: &VideoInfo, picked: Option<&str>) -> Option<String> {
        let settings = self.settings.get();
        rules::file_name(
            &settings.rules.list,
            &RuleSubject {
                video,
                preset: None,
                file_types: &settings.file_types,
                known_size: None,
            },
            picked,
        )
    }

    /// Where a download of `video` would go, with `preset` (`None` for a post): the folder of the rule `picked` for it
    /// (by ID) when it picks one, else of the last rule that matches, else the preset's own folder, else the download
    /// folder. Adding uses it, and the preview card and Pending show it.
    pub fn destination(
        &self,
        video: &VideoInfo,
        preset: Option<&Preset>,
        picked: Option<&str>,
    ) -> Destination {
        let settings = self.settings.get();
        rules::destination(
            &settings.rules.list,
            &RuleSubject {
                video,
                preset,
                file_types: &settings.file_types,
                known_size: None,
            },
            picked,
            &settings.downloads.resolved_folder(),
        )
    }

    fn resolve_destination(
        &self,
        chosen: Option<String>,
        package_id: Option<i64>,
        video: &VideoInfo,
        preset: Option<&Preset>,
        picked: Option<&str>,
    ) -> Result<(String, bool, Option<FolderFrom>, Option<i64>), DownloadError> {
        if let Some(folder) = self.chosen_folder(chosen) {
            return Ok((folder, true, None, None));
        }
        if let Some(pkg_id) = package_id {
            let pkg = self.packages.get(pkg_id)?.ok_or(PackageError::NotFound)?;
            let _ = self.packages.touch(pkg_id);
            return Ok((
                pkg.folder,
                false,
                Some(FolderFrom::Package {
                    id: pkg.id,
                    name: pkg.name,
                }),
                Some(pkg.id),
            ));
        }
        let (folder, folder_from) = self.folder_by_rules(video, preset, picked);
        Ok((folder, false, folder_from, None))
    }

    /// The folder the rules give a download of `video` (`destination`), and what gave it, kept with the download: the
    /// rule by its ID, since its number changes when the rules are reordered.
    fn folder_by_rules(
        &self,
        video: &VideoInfo,
        preset: Option<&Preset>,
        picked: Option<&str>,
    ) -> (String, Option<FolderFrom>) {
        let settings = self.settings.get();
        let rules = &settings.rules.list;
        let destination = rules::destination(
            rules,
            &RuleSubject {
                video,
                preset,
                file_types: &settings.file_types,
                known_size: None,
            },
            picked,
            &settings.downloads.resolved_folder(),
        );
        let from = match destination.source {
            DestinationSource::Rule { number } => (number as usize)
                .checked_sub(1)
                .and_then(|index| rules.get(index))
                .map(|rule| FolderFrom::Rule {
                    id: rule.id.clone(),
                }),
            DestinationSource::Preset => Some(FolderFrom::Preset),
            DestinationSource::DownloadFolder => Some(FolderFrom::DownloadFolder),
            DestinationSource::Chosen | DestinationSource::Package { .. } => None,
        };
        if debug_log::verbose() {
            let via = match &from {
                Some(FolderFrom::Rule { id }) => format!("rule {id}"),
                Some(FolderFrom::Preset) => "preset folder".to_owned(),
                Some(FolderFrom::DownloadFolder) => "download folder".to_owned(),
                Some(FolderFrom::Package { name, .. }) => format!("package {name}"),
                None => "chosen/default".to_owned(),
            };
            debug_log::write_verbose(
                Area::Downloads,
                format_args!(
                    "Destination for {} via {via} -> {}",
                    video.video_id, destination.folder
                ),
            );
        }
        (destination.folder, from)
    }

    /// Snapshot of all settings, used off-lock when previews or downloads evaluate rules alongside cookie sources.
    pub fn settings_snapshot(&self) -> Settings {
        self.settings.get()
    }

    /// How downloads run: where they go, how many at once, the speed limit, the cookies browser, and how fast posts
    /// are read.
    pub fn options(&self) -> DownloadSettings {
        self.settings.get().downloads
    }

    /// Saves how downloads run, and starts more right away if more can run at once. The speed limit is checked and
    /// written as yt-dlp writes it ("2M"); an empty one means no limit. A blank folder means the default one, and so
    /// does a blank name for posts' files; a name that could lose files is refused (`post_names::check`).
    pub fn set_options(
        &self,
        options: DownloadSettings,
    ) -> Result<DownloadSettings, DownloadError> {
        let options = DownloadSettings {
            folder: options
                .folder
                .map(|folder| folder.trim().to_owned())
                .filter(|folder| !folder.is_empty()),
            at_once: at_once_within(options.at_once),
            site_at_once: at_once_within(options.site_at_once),
            rate_limit: normalize_rate_limit(options.rate_limit.as_deref())?,
            cookies_browser: options.cookies_browser,
            site_cookie_sources: crate::browsers::normalize_site_cookie_sources(
                options.site_cookie_sources,
            ),
            post_file_name: post_names::check(&options.post_file_name)
                .map_err(|error| DownloadError::PostFileName { error })?,
            pacing: options.pacing.normalized(MAX_AT_ONCE),
            hourly_file_limit: DownloadSettings::normalized_hourly_limit(options.hourly_file_limit),
            unpack: UnpackSettings {
                passwords: UnpackSettings::normalized_passwords(options.unpack.passwords),
                ..options.unpack
            },
            save_past_passwords: options.save_past_passwords,
            double_click: options.double_click.normalized(),
            clean_up_empty_folders: options.clean_up_empty_folders,
            preferred_mirror_hosts: crate::mirrors::normalized_preferred_hosts(
                options.preferred_mirror_hosts,
            ),
            pixiv_banned_tags: crate::pixiv_tags::normalize(options.pixiv_banned_tags),
        };
        self.settings
            .update(|settings| settings.downloads = options.clone())
            .map_err(|error| DownloadError::Storage {
                detail: error.to_string(),
            })?;
        self.schedule();
        Ok(options)
    }

    /// The item's log: yt-dlp's output for each of its runs.
    pub fn log_path(&self, id: i64) -> PathBuf {
        self.logs_folder.join(format!("{id}.log"))
    }

    /// The end of a download's log, for the Queue's log viewer: at most `LOG_VIEW_BYTES`, so a long one stays light.
    pub fn log(&self, id: i64) -> Result<DownloadLog, DownloadError> {
        crate::bug_report::read_end(&self.log_path(id), LOG_VIEW_BYTES)
            .map(|(text, cut)| DownloadLog { text, cut })
            .ok_or(DownloadError::NotFound)
    }

    /// Starts waiting items while there's room, in the queue's order: the order they were added, apart from those
    /// Download Next moved to the front. Downloads at Once bounds them all (unless it's Unlimited), and a site's
    /// downloads wait while as many of them run as it may have at once (`DownloadSettings::site_limit`): a site that
    /// limits how fast it's read (Instagram, X, Pixiv, Tumblr) as Settings → Pacing lets it, since each of them pauses
    /// between its files on its own, any other as Downloads per Site does. Downloads from other sites go ahead of it
    /// meanwhile. One that's held (`Hold`: its site asked to slow down, or the hourly limit is reached) waits too, until
    /// a thread schedules again once its hold ends (`watch_holds`).
    fn schedule(&self) {
        let options = self.settings.get().downloads;
        let most_at_once = options.most_at_once();
        let mut started = Vec::new();
        let mut long_path_notices = Vec::new();
        {
            let mut state = lock(&self.state);
            // Through a plain reference, so the items and the running map can be borrowed at once.
            let contents = &mut *state;
            self.settle_holds(&mut contents.items, now_ms());
            // What the downloads already running need on their drives, and those started below once each starts.
            let mut reserved = Reserved::of_running(&contents.items);
            // Each item's site and how many of its downloads may run at once, worked out once for the whole pass.
            let limits: Vec<Option<(String, usize)>> = contents
                .items
                .iter()
                .map(|item| match item.state {
                    QueueState::Waiting | QueueState::Running => {
                        options.site_limit(&item.video.url)
                    }
                    _ => None,
                })
                .collect();
            let mut running_on: HashMap<&str, usize> = HashMap::new();
            for (item, limit) in contents.items.iter().zip(&limits) {
                if item.state == QueueState::Running
                    && let Some((site, _)) = limit
                {
                    *running_on.entry(site).or_default() += 1;
                }
            }
            while contents.running.len() < most_at_once {
                let may_start = |index: usize| {
                    let item = &contents.items[index];
                    item.state == QueueState::Waiting
                        && item.hold.is_none()
                        && limits[index].as_ref().is_none_or(|(site, most)| {
                            running_on.get(site.as_str()).copied().unwrap_or(0) < *most
                        })
                };
                // A download the person just started in the check window goes first: the window holds it meanwhile.
                let Some(index) = (0..contents.items.len())
                    .find(|&index| {
                        contents.items[index].recovery.offer.is_some() && may_start(index)
                    })
                    .or_else(|| (0..contents.items.len()).find(|&index| may_start(index)))
                else {
                    break;
                };
                let item = &mut contents.items[index];
                // A download that won't fit waits, held, and the next one is tried.
                if let Some(hold) = self.room_hold(item, &mut reserved, now_ms()) {
                    item.hold = Some(hold);
                    continue;
                }
                item.state = QueueState::Running;
                item.progress = Some(match item.progress.take() {
                    Some(saved) if saved.has_meaningful_progress() => DownloadProgress {
                        stage: DownloadStage::Starting,
                        speed: None,
                        eta: None,
                        ..saved
                    },
                    _ => DownloadProgress::at(DownloadStage::Starting),
                });
                debug_log::write(
                    Area::Downloads,
                    format_args!("#{} {} starts", item.id, log_target(item)),
                );
                if let Err(error) = self.store.update(item) {
                    item.state = QueueState::Failed;
                    item.error = Some(error);
                    continue;
                }
                if let Some((site, _)) = &limits[index] {
                    *running_on.entry(site).or_default() += 1;
                }
                let (mut job, long_path_notice) = self.job_spec_and_notice(item);
                if let Some(notice) = long_path_notice {
                    long_path_notices.push(notice);
                }
                job.window_offer = item
                    .recovery
                    .offer
                    .take()
                    .map(|offered| self.job_offer(item.id, offered));
                let cancel = CancelToken::new();
                contents.running.insert(
                    item.id,
                    Running {
                        cancel: cancel.clone(),
                        end_request: None,
                        downloaded: false,
                        started_at: Instant::now(),
                        transferred_bytes: 0,
                    },
                );
                started.push((job, cancel));
            }
            // Any direct download that did not start right away (queue full, paused, or lacking room) drops its
            // already-open HTTP response so no idle socket stays open; headers stay in memory for when it starts.
            let mut runtime = lock(&self.direct_runtime);
            for item in contents
                .items
                .iter()
                .filter(|item| item.state == QueueState::Waiting && item.direct.is_some())
            {
                if let Some(entry) = runtime.get_mut(&item.id) {
                    entry.opened = None;
                }
            }
        }
        for (job, cancel) in started {
            self.start(job, cancel);
        }
        self.notify();
        for notice in long_path_notices {
            self.listener.long_paths_needed(notice);
        }
    }

    #[cfg(test)]
    fn job_for(&self, item: &QueueItem) -> JobSpec {
        self.job_spec_and_notice(item).0
    }

    fn job_spec_and_notice(
        &self,
        item: &QueueItem,
    ) -> (JobSpec, Option<crate::system::LongPathsNotice>) {
        let settings = self.settings.get();
        let options = &settings.downloads;
        let subject = RuleSubject {
            video: &item.video,
            preset: item.preset.as_ref(),
            file_types: &settings.file_types.0,
            known_size: None,
        };
        let rule_cookies =
            rules::cookies_from_rule(&settings.rules.list, &subject, item.rule_id.as_deref())
                .map(|decided| decided.cookies_from);
        let pause = options.pause_for(&item.video.url);
        let post_count = item.video.post.map(|contents| {
            item.video
                .post_file_count()
                .unwrap_or(contents.images + contents.videos + contents.others)
        });
        let post_multi_folder = post_count.is_some_and(|count| count > 1);
        let folder = match (post_multi_folder, item.custom_name.as_deref()) {
            (true, Some(custom)) => PathBuf::from(&item.folder).join(custom),
            _ => PathBuf::from(&item.folder),
        };
        let long_paths = crate::system::long_paths_enabled();
        let name_room = post_names::name_room(&folder, None, long_paths);
        let long_name_room = post_names::name_room(&folder, None, true);
        let mut truncation_notice = None;
        let job = JobSpec {
            id: item.id,
            url: item.video.url.clone(),
            preset: item.preset.clone(),
            folder,
            temp_folder: temp_folder(item),
            log_path: self.log_path(item.id),
            overwrite: item.overwrite,
            yt_dlp: self.tools.executable(ToolId::YtDlp),
            ffmpeg: self.tools.executable(ToolId::Ffmpeg),
            deno: self.tools.executable(ToolId::Deno),
            caches: self.tools.cache_folder(),
            rate_limit: options.rate_limit.clone(),
            // Read in the download's own thread (`start`): it copies and reads the browsers' cookie databases, which
            // can take seconds, too long for the queue's lock or the main thread a save of Settings comes from.
            cookies: None,
            post: item.video.post.map(|contents| PostJob {
                gallery_dl: self.tools.executable(ToolId::GalleryDl),
                pause,
                files: item
                    .video
                    .post_file_count()
                    .unwrap_or(contents.images + contents.videos + contents.others),
                range: item.video.picked_post_files(),
                file_name: if !post_multi_folder && let Some(custom) = item.custom_name.as_deref() {
                    post_names::literal_file_name(custom)
                } else {
                    let template = item.file_name.as_deref().unwrap_or(&options.post_file_name);
                    let (format, truncated) =
                        post_names::gallery_format_checked(template, &item.video, name_room);
                    if !long_paths && truncated && long_name_room > name_room {
                        truncation_notice = Some(crate::system::LongPathsNotice {
                            kind: crate::system::LongPathsNoticeKind::Truncated,
                            item_title: item.video.title.clone(),
                        });
                    }
                    format
                },
            }),
            files: item.video.files,
            files_pause: pause,
            picked_files: if item
                .video
                .direct
                .as_ref()
                .is_some_and(|direct| direct.remote_archive_selectable == Some(false))
            {
                None
            } else {
                item.video.picked_shared_files()
            },
            shared_file_name: if item.video.files.is_some() || item.direct.is_some() {
                item.custom_name.clone().or_else(|| item.file_name.clone())
            } else {
                None
            },
            custom_name: item.custom_name.clone(),
            caught_links: item.caught_links.clone(),
            window_offer: None,
            direct: item.direct.as_ref().map(|file| {
                let mut runtime = lock(&self.direct_runtime);
                let (headers, opened, opened_total, preserve_headers) =
                    match runtime.get_mut(&item.id) {
                        Some(entry) => (
                            entry.headers.clone(),
                            entry.opened.take(),
                            entry.opened_total,
                            entry.preserve_headers,
                        ),
                        None => (Vec::new(), None, None, false),
                    };
                let mut file = file.clone();
                if file.store_id.is_none() {
                    file.store_id = item
                        .cookie_source
                        .as_ref()
                        .and_then(|source| source.container.clone());
                }
                DirectJob {
                    file,
                    headers,
                    preserve_headers,
                    opened,
                    opened_total,
                    browser_cookies: lock(&self.browser_cookies).as_ref().and_then(Weak::upgrade),
                }
            }),
            unpack: self.unpack_job(item, &options.unpack),
            // Downloaded before: unpacked again while the archives are all still there, else downloaded again.
            unpack_only: item
                .unpack_files
                .clone()
                .filter(|files| files.archives.iter().all(|archive| archive.exists())),
            password: item.password.clone(),
            stream_headers: if item.direct.is_none()
                && item
                    .video
                    .direct
                    .as_ref()
                    .is_some_and(|direct| direct.from_browser)
            {
                lock(&self.direct_runtime)
                    .get(&item.id)
                    .map(|entry| entry.headers.clone())
                    .unwrap_or_default()
            } else {
                Vec::new()
            },
            stream_store_id: if item.direct.is_none() {
                item.video
                    .direct
                    .as_ref()
                    .and_then(|direct| direct.store_id.clone())
            } else {
                None
            },
            stream_referer: if item.direct.is_none()
                && item
                    .video
                    .direct
                    .as_ref()
                    .is_some_and(|direct| direct.from_browser)
            {
                item.video
                    .direct
                    .as_ref()
                    .and_then(|direct| direct.page.clone())
            } else {
                None
            },
            stream_title: if item.direct.is_none()
                && item
                    .video
                    .direct
                    .as_ref()
                    .is_some_and(|direct| direct.from_browser)
            {
                let safe = crate::hosts::safe_name(&item.video.title);
                (!safe.is_empty()).then_some(safe)
            } else {
                None
            },
            browser_cookies: if item.direct.is_none()
                && item
                    .video
                    .direct
                    .as_ref()
                    .is_some_and(|direct| direct.from_browser)
            {
                lock(&self.browser_cookies).as_ref().and_then(Weak::upgrade)
            } else {
                None
            },
            cookie_source: item.cookie_source.clone(),
            rule_cookies,
            clip_range: (item.video.post.is_none()
                && item.direct.is_none()
                && item.video.files.is_none())
            .then_some(item.clip_range)
            .flatten(),
            exact_cut: item.video.post.is_none()
                && item.direct.is_none()
                && item.video.files.is_none()
                && item.clip_range.is_some()
                && item.exact_cut,
        };
        (job, truncation_notice)
    }

    /// A password for an archive the download brought that none of the known ones opened: it's kept with the download
    /// while the app runs and tried on its archives with them (`unpack_job`), and the download is retried, which only
    /// unpacks while its files are there. Once it opens an archive, it's kept for the next ones while Save Past
    /// Passwords is on, never in Settings' list.
    pub fn enter_archive_password(&self, id: i64, password: Password) -> Result<(), DownloadError> {
        {
            let mut state = lock(&self.state);
            let item = find(&mut state.items, id)?;
            if item.state != QueueState::Failed {
                return Err(DownloadError::WrongState);
            }
            item.archive_password = Some(password);
            self.put_back_in_line(item)?;
        }
        self.schedule();
        Ok(())
    }

    /// Whether a run of `item` unpacks its archives, and where, as decided when it runs: as the watched source it was
    /// picked from says (`SourceChoices`, by its page), else as the rules say (the one picked for it first,
    /// `rules::unpacking_rule`), else as Settings → Archives (`settings`) says. What becomes of an archive is always
    /// Settings'. An archive with a password is tried with Settings → Passwords' list, then the one typed for this
    /// download's archives and the one that opened its link, then the ones used before
    /// (`KnownPasswords::for_archive`); one that isn't the list's and opens an archive is told back, to be kept.
    fn unpack_job(&self, item: &QueueItem, settings: &UnpackSettings) -> Option<UnpackJob> {
        let decided = item
            .source
            .as_ref()
            .and_then(|source| self.source_choices.unpacking(source))
            .or_else(|| {
                let settings = self.settings.get();
                rules::unpacking_rule(
                    &settings.rules.list,
                    &RuleSubject {
                        video: &item.video,
                        preset: item.preset.as_ref(),
                        file_types: &settings.file_types,
                        known_size: None,
                    },
                    item.rule_id.as_deref(),
                )
                .map(|decided| decided.unpacking)
            });
        let place = match decided {
            Some(unpacking) => unpacking.place(),
            None => settings.enabled.then_some(settings.place),
        }?;
        let own: Vec<&Password> = [&item.archive_password, &item.password]
            .into_iter()
            .flatten()
            .collect();
        let tried = self.passwords.for_archive(&item.video.url, &own);
        let (known, link) = (Arc::clone(&self.passwords), item.video.url.clone());
        Some(UnpackJob {
            place,
            after: settings.after,
            passwords: tried.passwords,
            listed: tried.listed,
            opened: Some(OpenedWith::new(move |password| {
                if let Some(password) = Password::new(password) {
                    known.remember(&link, &password);
                }
            })),
        })
    }

    fn start(&self, job: JobSpec, cancel: CancelToken) {
        let Some(queue) = self.myself.upgrade() else {
            return;
        };
        thread::spawn(move || {
            let mut job = job;
            let options = queue.options();
            let lookup = browsers::CookieLookup {
                global_choice: options.cookies_browser,
                site_sources: &options.site_cookie_sources,
                rule_source: job.rule_cookies.as_ref(),
                explicit_source: job.cookie_source.as_ref(),
            };
            // What Tsundoku downloads itself (a file host's files, a browser's download) uses none of it.
            let uses_a_tool = job.unpack_only.is_none()
                && (job.post.is_some() || job.direct.is_none() && job.files.is_none());
            let closed = uses_a_tool
                .then(|| browsers::closed_browser(&lookup, &job.url))
                .flatten();
            let id = job.id;
            let outcome = match closed {
                Some(browser) => JobOutcome::NeedsBrowser(Some(browser.display_name().to_owned())),
                None => {
                    job.cookies = browsers::cookies_for_lookup(&lookup, &job.url);
                    queue.runner.run(&job, &cancel, &mut |progress| {
                        queue.report_progress(id, progress)
                    })
                }
            };
            // Instagram's "rate-limit reached or login required" waits like a slow-down while signed in; the
            // browsers are read here, outside the queue's lock.
            let outcome = match outcome {
                JobOutcome::Failed(DownloadError::YtDlp { error }) if error.may_be_slow_down() => {
                    let options = queue.options();
                    let lookup = browsers::CookieLookup {
                        global_choice: options.cookies_browser,
                        site_sources: &options.site_cookie_sources,
                        rule_source: job.rule_cookies.as_ref(),
                        explicit_source: job.cookie_source.as_ref(),
                    };
                    JobOutcome::Failed(DownloadError::YtDlp {
                        error: browsers::slow_down_if_signed_in_for_lookup(
                            error, &lookup, &job.url,
                        ),
                    })
                }
                // Pixiv's sign-in is Tsundoku's own, which Settings → Sign-Ins fixes.
                JobOutcome::Failed(DownloadError::YtDlp { error }) => {
                    JobOutcome::Failed(DownloadError::YtDlp {
                        error: pixiv_account::explain(error, &job.url),
                    })
                }
                other => other,
            };
            queue.finish(&job, outcome);
        });
    }

    fn report_progress(&self, id: i64, progress: DownloadProgress) {
        let mut emitted = progress;
        {
            let mut state = lock(&self.state);
            if let Some(item) = state.items.iter_mut().find(|item| item.id == id) {
                if !emitted.has_meaningful_progress()
                    && matches!(
                        emitted.stage,
                        DownloadStage::Starting
                            | DownloadStage::DownloadingVideo
                            | DownloadStage::DownloadingAudio
                            | DownloadStage::Downloading
                    )
                    && let Some(prev) = item
                        .progress
                        .as_ref()
                        .filter(|saved| saved.has_meaningful_progress())
                {
                    emitted = DownloadProgress {
                        stage: emitted.stage,
                        speed: None,
                        eta: None,
                        ..prev.clone()
                    };
                }
                if let Some(total) = emitted.total_bytes.filter(|&bytes| bytes > 0) {
                    if let Some(direct) = &mut item.direct
                        && direct.expected_size.is_none()
                    {
                        direct.expected_size = Some(total);
                    }
                    if let Some(files) = &mut item.video.files
                        && files.count == 1
                        && files.bytes == 0
                    {
                        files.bytes = total;
                        if let Some(direct_details) = &mut item.video.direct {
                            direct_details.size_unknown = false;
                        }
                    }
                }
                item.progress = Some(emitted.clone());
            }
            if (emitted.speed.is_some_and(|speed| speed > 0.0)
                || emitted.downloaded_bytes.is_some())
                && let Some(running) = state.running.get_mut(&id)
            {
                if emitted.speed.is_some_and(|speed| speed > 0.0) {
                    running.downloaded = true;
                }
                if let Some(bytes) = emitted.downloaded_bytes {
                    running.transferred_bytes = running.transferred_bytes.max(bytes);
                }
            }
        }
        self.listener.progress(id, &emitted);
    }

    /// Settles a run: done (and recorded in the history), failed, stopped, or removed if it was cancelled.
    fn finish(&self, job: &JobSpec, outcome: JobOutcome) {
        // The links inside a post it downloaded, for Pending once the queue's lock is let go.
        let mut post_links = Vec::new();
        let mut long_path_notice = None;
        // Where a download renamed while it ran goes now that it's done, moved once the queue's lock is let go.
        let mut planned_move = None;
        let mut state = lock(&self.state);
        let running = state.running.remove(&job.id);
        let elapsed = running
            .as_ref()
            .map_or(Duration::ZERO, |running| running.started_at.elapsed());
        let transferred_bytes = running
            .as_ref()
            .map_or(0, |running| running.transferred_bytes);
        let downloaded = running.as_ref().is_some_and(|running| running.downloaded);
        let end_request = running.and_then(|running| running.end_request);
        let stopped = end_request.is_some() || outcome == JobOutcome::Cancelled;
        // Why the run failed, for the debug log, which says it with where that left the download.
        let failure = match &outcome {
            JobOutcome::Failed(error) if debug_log::writing() => Some(if job.direct.is_some() {
                direct_failure_text(error)
            } else {
                debug_log::described(error)
            }),
            JobOutcome::NeedsCheck(_) => {
                Some("its site showed a check only a person can pass".to_owned())
            }
            JobOutcome::NeedsBrowser(_) => {
                Some("its browser was closed and fresh cookies are needed".to_owned())
            }
            _ => None,
        };
        if end_request == Some(EndRequest::Cancel) {
            let removed_target = if job.direct.is_some() {
                "direct download"
            } else {
                job.url.as_str()
            };
            debug_log::write(
                Area::Downloads,
                format_args!("#{} {} removed while it ran", job.id, removed_target),
            );
            // The files go first, so once the item is gone, they are too.
            remove_folder(&job.temp_folder);
            state.items.retain(|item| item.id != job.id);
            lock(&self.direct_runtime).remove(&job.id);
            let _ = self.store.delete(job.id);
            drop(state);
        } else if let Some(EndRequest::SwitchMirror(target_url)) = end_request {
            remove_folder(&job.temp_folder);
            lock(&self.direct_runtime).remove(&job.id);
            if let Ok(item) = find(&mut state.items, job.id) {
                apply_mirror_switch(item, &target_url);
                let _ = self.store.update(item);
            }
            drop(state);
        } else if let Ok(item) = find(&mut state.items, job.id) {
            let previous_progress = item.progress.take();
            // A lost connection or a used-up download limit is tried again by itself, unless the user ended the run.
            let retry = match (&end_request, &outcome) {
                (None, JobOutcome::Failed(error)) => {
                    item.recovery.after_failure(error, now_ms(), downloaded)
                }
                _ => None,
            };
            let held_for_pause = end_request == Some(EndRequest::Hold);
            match (end_request, outcome) {
                // Downloaded: Resume or Retry only unpacks.
                (end_request, JobOutcome::NotUnpacked { files, error }) => {
                    item.unpack_files = Some(files);
                    match error {
                        Some(error) if end_request.is_none() => {
                            item.state = QueueState::Failed;
                            item.error = Some(error);
                        }
                        _ if end_request == Some(EndRequest::Hold) => {
                            item.state = QueueState::Waiting
                        }
                        _ => item.state = QueueState::Stopped,
                    }
                }
                // Pause Everything: back in line, its partial files kept, until the downloads are resumed. One that
                // finished or needs a check as it was paused is taken as it ended.
                (Some(EndRequest::Hold), JobOutcome::Cancelled | JobOutcome::Failed(_)) => {
                    item.state = QueueState::Waiting
                }
                (Some(EndRequest::Stop), _) | (_, JobOutcome::Cancelled) => {
                    item.state = QueueState::Stopped
                }
                // The site answered "too many requests": its downloads wait, this one with them, keeping its partial
                // files.
                (_, JobOutcome::Failed(error))
                    if asked_to_slow_down(&error) && sites::site_of(&item.video.url).is_some() =>
                {
                    self.note_slow_down(&item.video.url);
                    item.state = QueueState::Waiting;
                }
                // It waits with its partial files (`Recovery::after_failure`), then runs again.
                (_, JobOutcome::Failed(_)) if retry.is_some() => {
                    item.state = QueueState::Waiting;
                }
                // Its link needs a password it doesn't have, or the one it had no longer opens it: it runs again with
                // each password Tsundoku knows, then waits for the person to enter one.
                (
                    _,
                    JobOutcome::Failed(DownloadError::YtDlp {
                        error: PreviewError::PasswordNeeded { .. },
                    }),
                ) => {
                    item.state = QueueState::Waiting;
                    self.try_next_password(item);
                }
                // It waits, with the files it could download saved, until a person opens the check. A file the window
                // saved meanwhile no longer waits for it.
                (_, JobOutcome::NeedsCheck(mut check)) => {
                    item.state = QueueState::Waiting;
                    check.pages.retain(|page| {
                        !item.caught_links.iter().any(|link| {
                            page.takes(link) && crate::hosts::windowed::is_saved_link(link)
                        })
                    });
                    item.recovery.check = (!check.pages.is_empty()).then_some(check);
                }
                (_, JobOutcome::NeedsBrowser(browser)) => {
                    item.state = QueueState::Waiting;
                    item.recovery.browser_closed = Some(browser);
                }
                (_, JobOutcome::Failed(error)) => {
                    if !item.mirrors.is_empty() {
                        let (status, error_kind) =
                            crate::mirrors::status_from_download_error(&error);
                        crate::mirrors::set_mirror_status(
                            &mut item.mirrors,
                            &item.video.url,
                            status,
                            Some(error_kind),
                        );
                    }
                    item.state = QueueState::Failed;
                    item.error = Some(error);
                }
                (
                    _,
                    JobOutcome::Finished {
                        mut files,
                        format,
                        shared,
                    },
                ) => {
                    if item.custom_name.is_none() {
                        name_after_its_file(&mut item.video, &files);
                    }
                    if item.custom_name != job.custom_name
                        && let Some(new_name) = item.custom_name.as_deref()
                    {
                        match apply_queued_rename(Path::new(&item.folder), new_name, &files) {
                            Ok(renamed) => files = renamed,
                            Err(error) => debug_log::write(
                                Area::Downloads,
                                format_args!(
                                    "#{} queued rename to {:?} failed: {:?}",
                                    item.id, new_name, error
                                ),
                            ),
                        }
                    }
                    if !item.mirrors.is_empty() {
                        crate::mirrors::set_mirror_status(
                            &mut item.mirrors,
                            &item.video.url,
                            crate::mirrors::MirrorStatus::Ready,
                            None,
                        );
                    }
                    match self.record(item, &files, &shared, format) {
                        Ok(result) => {
                            planned_move = item
                                .move_when_done
                                .take()
                                .map(|planned| (result.download_id, item.folder.clone(), planned));
                            item.state = QueueState::Done;
                            item.result = Some(result);
                            remove_folder(&job.temp_folder);
                            self.site_worked(&item.video.url);
                            if let Some(password) = &item.password {
                                // One Tsundoku tried by itself is saved with the item now that it opened the link,
                                // and kept for its site's next links while Save Past Passwords is on.
                                let _ = self.store.set_password(item);
                                self.passwords.remember(&item.video.url, password);
                            }
                            item.recovery = Recovery::default();
                            item.caught_links.clear();
                            item.unpack_files = None;
                            item.archive_password = None;
                            lock(&self.direct_runtime).remove(&item.id);
                            post_links = item.video.links.clone();
                        }
                        Err(error) => {
                            item.state = QueueState::Failed;
                            item.error = Some(error);
                        }
                    }
                }
            }
            if item.state == QueueState::Stopped || held_for_pause {
                item.progress = previous_progress
                    .as_ref()
                    .and_then(DownloadProgress::paused_snapshot);
            }
            if item.state == QueueState::Failed
                && !crate::system::long_paths_enabled()
                && item.error.as_ref().is_some_and(|error| {
                    crate::system::is_path_too_long_message(&error.to_string())
                })
            {
                long_path_notice = Some(crate::system::LongPathsNotice {
                    kind: crate::system::LongPathsNoticeKind::PathTooLongError,
                    item_title: item.video.title.clone(),
                });
            }
            let reported_bytes = item
                .result
                .as_ref()
                .and_then(|result| result.file_size)
                .and_then(|size| u64::try_from(size).ok())
                .unwrap_or(transferred_bytes);
            log_finished(item, failure.as_deref(), elapsed, reported_bytes);
            let _ = self.store.update(item);
            drop(state);
        }
        // A file offered from the check window that the run never answered for: the window saves it, unless the
        // download was stopped or removed.
        if let Some(offer) = &job.window_offer {
            offer.settle(stopped);
        }
        if let Some((download_id, from, planned)) = planned_move
            && let Err(error) = self.move_done_files(
                job.id,
                download_id,
                Path::new(&from),
                planned.folder.clone(),
                planned.folder_from,
            )
        {
            debug_log::write(
                Area::Downloads,
                format_args!(
                    "#{} couldn't move to {} once done: {error:?}",
                    job.id, planned.folder
                ),
            );
        }
        crate::post_links::send(&post_links);
        if let Some(notice) = long_path_notice {
            self.listener.long_paths_needed(notice);
        }
        self.schedule();
    }

    /// Records a finished download in the history: its file, or every file of a post or a file host's link with the
    /// size of all of them, its preset's name (empty for a post or a file host's link) and kind, the password that
    /// opened its link, and for a file host's link the paths in the share of the files it took (`shared`).
    fn record(
        &self,
        item: &QueueItem,
        files: &[PathBuf],
        shared: &[String],
        format: Option<String>,
    ) -> Result<DownloadResult, DownloadError> {
        let video = &item.video;
        let kind = rules::download_kind(video, item.preset.as_ref());
        let file_path = files.first().ok_or(DownloadError::NoFile)?;
        let saved: Vec<SavedFile> = files
            .iter()
            .map(|file| SavedFile {
                path: file.display().to_string(),
                size: fs::metadata(file)
                    .ok()
                    .map(|metadata| metadata.len() as i64),
            })
            .collect();
        // Two files of one path (some hosts allow it) are one path taken.
        let mut seen = HashSet::new();
        let share_paths: Vec<String> = shared
            .iter()
            .filter(|path| seen.insert(path.as_str()))
            .cloned()
            .collect();
        let sizes: Vec<i64> = saved.iter().filter_map(|file| file.size).collect();
        let file_size = (!sizes.is_empty()).then(|| sizes.iter().sum());
        let origin = if video
            .direct
            .as_ref()
            .is_some_and(|direct| direct.from_browser)
            || item
                .direct
                .as_ref()
                .is_some_and(|direct| direct.browser.is_some())
        {
            crate::history::HistoryOrigin::Browser
        } else {
            crate::history::HistoryOrigin::Tsundoku
        };
        let download = NewDownload {
            preset: item
                .preset
                .as_ref()
                .map(|preset| preset.name.clone())
                .unwrap_or_default(),
            file_path: file_path.display().to_string(),
            files: if video.post.is_some() || video.files.is_some() {
                saved
            } else {
                Vec::new()
            },
            file_size,
            format,
            downloaded_at: seconds_since_epoch(),
            origin,
            kind,
            share_paths,
            rule_details: RuleDetails::of(video, item.preset.as_ref()),
        };
        let download_id = self
            .history
            .record_opened_with_aliases(video, &download, item.password.as_ref(), &item.mirrors)
            .map_err(|error| DownloadError::Storage {
                detail: error.to_string(),
            })?;
        keep_file_link(&self.history, item, download_id);
        Ok(DownloadResult {
            file_path: download.file_path,
            file_size,
            download_id,
        })
    }

    fn notify(&self) {
        if let Some(previews) = crate::preview_thumbnails::previews() {
            previews.prune_soon();
        }
        let items = self.items();
        self.listener.changed(&items);
    }
}

fn apply_mirror_switch(item: &mut QueueItem, target_url: &str) {
    let previous_url = item.video.url.clone();
    let previous_failed_status = item
        .error
        .as_ref()
        .map(crate::mirrors::status_from_download_error);
    if let Some((status, error_kind)) = previous_failed_status {
        crate::mirrors::set_mirror_status(
            &mut item.mirrors,
            &previous_url,
            status,
            Some(error_kind),
        );
    } else {
        crate::mirrors::ensure_mirror(
            &mut item.mirrors,
            crate::mirrors::mirror_from_video(&item.video, crate::mirrors::MirrorStatus::Untried),
        );
    }

    let sanitized_target = crate::mirrors::sanitize_url_for_storage(target_url);
    let target_meta = item
        .mirrors
        .iter()
        .find(|mirror| {
            crate::mirrors::canonical_mirror_url(&mirror.url)
                == crate::mirrors::canonical_mirror_url(&sanitized_target)
        })
        .cloned();
    let prev_count = item
        .video
        .files
        .map(|f| f.count)
        .or_else(|| {
            item.video
                .post
                .map(|p| (p.images + p.videos + p.others).max(1))
        })
        .unwrap_or(1);
    let prev_bytes = crate::mirrors::known_total_bytes(&item.video).unwrap_or(0);

    let host_domain = crate::mirrors::normalized_host(&sanitized_target)
        .unwrap_or_else(|| item.video.site_name.clone());
    let built_in_host = crate::hosts::Host::of(&sanitized_target);
    let is_tool_host = crate::sites::host(&sanitized_target).is_some_and(|host| {
        crate::sites::on_domain(&host, "gofile.io")
            || crate::sites::on_domain(&host, "pixeldrain.com")
    });

    item.video.url = sanitized_target.clone();
    item.video.site_name = built_in_host
        .map(|host| host.domains()[0].to_owned())
        .unwrap_or(host_domain);
    item.video.site = target_meta
        .as_ref()
        .and_then(|meta| meta.site.clone())
        .or_else(|| built_in_host.map(|host| host.site().to_owned()))
        .unwrap_or_else(|| item.video.site_name.clone());
    item.video.video_id = target_meta
        .as_ref()
        .and_then(|meta| meta.video_id.clone())
        .unwrap_or_else(|| direct_video_id(&sanitized_target, &item.video.title));

    if built_in_host.is_some() {
        item.video.files = Some(crate::metadata::FileContents {
            count: prev_count,
            bytes: prev_bytes,
        });
        item.video.post = None;
        item.video.post_files.clear();
        item.video.direct = None;
        item.direct = None;
        if item.video.files.is_some() {
            item.preset = None;
        }
    } else if is_tool_host {
        item.video.post = Some(crate::metadata::PostContents {
            images: 0,
            videos: 0,
            others: prev_count,
        });
        item.video.files = None;
        item.video.post_files.clear();
        item.video.shared_files.clear();
        item.video.direct = None;
        item.direct = None;
        item.preset = None;
    } else if item.preset.is_none() {
        item.video.files = Some(crate::metadata::FileContents {
            count: 1,
            bytes: prev_bytes,
        });
        item.video.post = None;
        item.video.post_files.clear();
        item.video.shared_files.clear();
        item.video.direct = Some(DirectDetails {
            from_browser: false,
            page: None,
            size_unknown: prev_bytes == 0,
            store_id: None,
            ..DirectDetails::default()
        });
        item.direct = Some(DirectFile {
            download_url: sanitized_target.clone(),
            file_name: item.video.title.clone(),
            expected_size: (prev_bytes > 0).then_some(prev_bytes),
            browser: None,
            store_id: None,
            followed_link: None,
        });
    }

    item.state = QueueState::Waiting;
    item.error = None;
    item.progress = None;
    item.unpack_files = None;
    item.caught_links.clear();
    item.recovery = Recovery::default();
    item.previous_download = None;
}

fn cache_preview(video: &VideoInfo) {
    if let (Some(url), Some(previews)) = (
        video.thumbnail_url.as_deref(),
        crate::preview_thumbnails::previews(),
    ) {
        previews.cache_soon(url);
    }
}

/// A speed limit as yt-dlp's `--limit-rate` takes it: bytes per second, with an optional K, M or G ("500K", "4.2M").
/// Blank means no limit.
/// Downloads at once as they're kept: `NO_LIMIT` (Unlimited), or 1 to `MAX_AT_ONCE`.
fn at_once_within(at_once: u32) -> u32 {
    match at_once {
        NO_LIMIT => NO_LIMIT,
        at_once => at_once.min(MAX_AT_ONCE),
    }
}

fn normalize_rate_limit(text: Option<&str>) -> Result<Option<String>, DownloadError> {
    let text = text.unwrap_or_default().trim();
    if text.is_empty() {
        return Ok(None);
    }
    let (number, unit) = match text.char_indices().last() {
        Some((index, unit)) if unit.is_ascii_alphabetic() => {
            (&text[..index], Some(unit.to_ascii_uppercase()))
        }
        _ => (text, None),
    };
    let is_number = number.parse::<f64>().is_ok_and(|value| value > 0.0)
        && number
            .chars()
            .all(|character| character.is_ascii_digit() || character == '.');
    match unit {
        None | Some('K' | 'M' | 'G') if is_number => Ok(Some(format!(
            "{number}{}",
            unit.map(String::from).unwrap_or_default()
        ))),
        _ => Err(DownloadError::InvalidRateLimit {
            value: text.to_owned(),
        }),
    }
}

fn find(items: &mut [QueueItem], id: i64) -> Result<&mut QueueItem, DownloadError> {
    items
        .iter_mut()
        .find(|item| item.id == id)
        .ok_or(DownloadError::NotFound)
}

/// Where an item's partial files go: a folder of its own in the destination folder, so moving the finished file is a
/// rename on the same drive. The check window saves a file there too, for a host whose download runs in it.
fn temp_folder(item: &QueueItem) -> PathBuf {
    Path::new(&item.folder).join(format!(".tsundoku-{}", item.id))
}

/// Best effort: a folder that can't be deleted (a file still open in another app) only wastes space.
fn remove_folder(folder: &Path) {
    let _ = fs::remove_dir_all(folder);
}

fn log_target(item: &QueueItem) -> &str {
    if item.direct.is_some() {
        &item.video.site
    } else {
        &item.video.url
    }
}

fn direct_failure_text(error: &DownloadError) -> String {
    match error {
        DownloadError::DirectLinkExpired { site, .. } => {
            format!("direct link expired on {site}")
        }
        DownloadError::YtDlp { .. } => "direct transfer error".to_owned(),
        other => debug_log::described(other),
    }
}

/// Writes in the debug log that a download joined the queue: what it is, and the folder and preset it starts with.
fn log_added(item: &QueueItem) {
    if !debug_log::writing() {
        return;
    }
    if item.direct.is_some() {
        debug_log::write(
            Area::Downloads,
            format_args!(
                "#{} direct download on {} added, into {}",
                item.id, item.video.site, item.folder
            ),
        );
        return;
    }
    debug_log::write(
        Area::Downloads,
        format_args!(
            "#{} {} added: {}, into {}{}",
            item.id,
            item.video.url,
            debug_log::described_video(&item.video),
            item.folder,
            item.preset
                .as_ref()
                .map(|preset| format!(" with the preset {}", preset.name))
                .unwrap_or_default()
        ),
    );
}

/// Writes in the debug log where a run left a download: done with its files, failed and why, stopped, or waiting to
/// run again, after `failure` (the run's error) when it failed.
fn log_finished(item: &QueueItem, failure: Option<&str>, elapsed: Duration, bytes: u64) {
    if !debug_log::writing() {
        return;
    }
    let summary = debug_log::format_bytes_rate(bytes, elapsed);
    let elapsed_text = debug_log::format_elapsed(elapsed);
    let how = match item.state {
        QueueState::Done if item.direct.is_some() => format!("done ({summary})"),
        QueueState::Done => item.result.as_ref().map_or_else(
            || format!("done ({summary})"),
            |result| format!("done ({summary}): {}", debug_log::described(result)),
        ),
        QueueState::Failed if item.direct.is_some() => item.error.as_ref().map_or_else(
            || format!("failed after {elapsed_text}"),
            |error| {
                format!(
                    "failed after {elapsed_text}: {}",
                    direct_failure_text(error)
                )
            },
        ),
        QueueState::Failed => item.error.as_ref().map_or_else(
            || format!("failed after {elapsed_text}"),
            |error| {
                format!(
                    "failed after {elapsed_text}: {}",
                    debug_log::described(error)
                )
            },
        ),
        QueueState::Stopped => format!("stopped after {elapsed_text}"),
        QueueState::Waiting => match failure {
            Some(failure) => format!("waits to run again after {elapsed_text}, after: {failure}"),
            None => format!("waits to run again after {elapsed_text}"),
        },
        QueueState::Running => format!("still running after {elapsed_text}"),
    };
    debug_log::write(
        Area::Downloads,
        format_args!("#{} {} {how}", item.id, log_target(item)),
    );
}

fn prune_logs(logs_folder: &Path, lifetime: Duration) {
    let Ok(entries) = fs::read_dir(logs_folder) else {
        return;
    };
    for entry in entries.flatten() {
        let is_old = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age > lifetime);
        if is_old
            && entry
                .path()
                .extension()
                .is_some_and(|extension| extension == "log")
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn seconds_since_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

/// A file host's link read through the check window is named after the link until its file is known: once it's
/// downloaded, it takes its file's name (`hosts::windowed`).
fn apply_queued_rename(
    known_destination: &Path,
    new_name: &str,
    files: &[PathBuf],
) -> Result<Vec<PathBuf>, crate::rename::DiskRenameError> {
    if files.len() == 1 {
        let renamed = crate::rename::rename_single_file(&files[0], new_name, true)?;
        return Ok(vec![renamed]);
    }
    if let Some(common) = crate::relocate::common_folder(files)
        && !crate::rename::same_path_ci(&common, known_destination)
        && let Some(rel) = crate::relocate::moved_within(&common, known_destination, Path::new(""))
        && let Some(first) = rel.components().next()
    {
        let top_sub = known_destination.join(first.as_os_str());
        if top_sub.is_dir() && crate::rename::no_foreign_entries_in_dir(&top_sub, files) {
            return crate::rename::rename_folder_in_place(&top_sub, new_name, files, true);
        }
    }
    let root = crate::relocate::common_folder(files)
        .filter(|dir| crate::rename::same_path_ci(dir, known_destination))
        .unwrap_or_else(|| known_destination.to_path_buf());
    crate::rename::move_files_into_new_subfolder(&root, new_name, files, true)
}

fn name_after_its_file(video: &mut VideoInfo, files: &[PathBuf]) {
    if windowed::is_named_after_link(video)
        && let [file] = files
        && let Some(name) = file.file_name().and_then(|name| name.to_str())
    {
        video.title = name.to_owned();
        if let Some(contents) = &mut video.files
            && contents.bytes == 0
        {
            contents.bytes = fs::metadata(file).map_or(0, |metadata| metadata.len());
        }
    }
}

/// Keeps the link a browser's file was taken from with its download in the history, which only names its page. Without
/// it the link isn't marked on that page, which is no reason to fail the download.
fn keep_file_link(history: &History, item: &QueueItem, download_id: i64) {
    let Some(direct) = item
        .direct
        .as_ref()
        .filter(|direct| direct.browser.is_some() || direct.followed_link.is_some())
    else {
        return;
    };
    if let Err(error) = history.keep_file_link(download_id, direct.link()) {
        debug_log::write(
            Area::Downloads,
            format_args!("#{} its link wasn't kept: {error}", item.id),
        );
    }
}

pub fn video_for_direct(offer: &crate::browser::Offer, size: Option<u64>) -> VideoInfo {
    let site = {
        let host = offer.site();
        if host.is_empty() {
            "direct".to_owned()
        } else {
            host
        }
    };
    let url = offer
        .page
        .clone()
        .or_else(|| offer.first_url.clone())
        .unwrap_or_else(|| offer.url.clone());
    let title = crate::hosts::safe_name(&offer.name);
    let video_id = direct_video_id(&url, &title);
    VideoInfo {
        site: site.clone(),
        site_name: site,
        video_id,
        url,
        title,
        uploader: None,
        account: None,
        duration_seconds: None,
        upload_date: None,
        thumbnail_url: None,
        best_height: None,
        post: None,
        files: Some(crate::metadata::FileContents {
            count: 1,
            bytes: size.unwrap_or(0),
        }),
        post_files: Vec::new(),
        shared_files: Vec::new(),
        playlist: None,
        tags: Vec::new(),
        pixiv: None,
        fanbox: None,
        links: Vec::new(),
        trackers: Vec::new(),
        direct: Some(DirectDetails {
            from_browser: true,
            page: offer.page.clone(),
            size_unknown: size.is_none(),
            store_id: offer.store_id.clone(),
            ..DirectDetails::default()
        }),
        checksum: None,
    }
}

/// Converts a video stream detected by the browser extension into a `VideoInfo` (and optional `DirectFile` for
/// progressive MP4/WebM/MKV streams; HLS and DASH leave `DirectFile` as `None` so `yt-dlp` muxes them).
pub fn video_for_stream(stream: &BrowserStream) -> (VideoInfo, Option<DirectFile>) {
    let site = {
        let host = stream.site();
        if host.is_empty() {
            "direct".to_owned()
        } else {
            host
        }
    };
    let raw_title = stream
        .page_title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let trimmed = stream.name.trim();
            (!trimmed.is_empty()).then_some(trimmed)
        })
        .unwrap_or("Video");
    let title = crate::hosts::safe_name(raw_title);
    let video_id = match stream
        .page_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(page) => {
            let mut hasher = Sha256::new();
            hasher.update(canonical_url(page).as_bytes());
            hasher.update([0]);
            hasher.update(canonical_url(&stream.url).as_bytes());
            hasher
                .finalize()
                .iter()
                .take(8)
                .map(|byte| format!("{byte:02x}"))
                .collect()
        }
        None => direct_video_id(&stream.url, &title),
    };
    let best_height = stream
        .resolution
        .as_deref()
        .and_then(|res| res.trim().trim_end_matches(['p', 'P']).parse::<u32>().ok())
        .filter(|height| *height > 0);
    let is_progressive = stream.kind == StreamKind::Progressive;
    let direct_file = if is_progressive {
        let file_name = progressive_stream_file_name(&title, &stream.name, &stream.mime);
        Some(DirectFile {
            download_url: stream.url.clone(),
            file_name,
            expected_size: stream.size,
            browser: None,
            store_id: stream.store_id.clone(),
            followed_link: None,
        })
    } else {
        None
    };
    let video = VideoInfo {
        site: site.clone(),
        site_name: site,
        video_id,
        url: stream.url.clone(),
        title,
        uploader: None,
        account: None,
        duration_seconds: None,
        upload_date: None,
        thumbnail_url: None,
        best_height,
        post: None,
        files: is_progressive.then_some(crate::metadata::FileContents {
            count: 1,
            bytes: stream.size.unwrap_or(0),
        }),
        post_files: Vec::new(),
        shared_files: Vec::new(),
        playlist: None,
        tags: Vec::new(),
        pixiv: None,
        fanbox: None,
        links: Vec::new(),
        trackers: Vec::new(),
        direct: Some(DirectDetails {
            from_browser: true,
            page: stream.page_url.clone(),
            size_unknown: stream.size.is_none(),
            store_id: stream.store_id.clone(),
            ..DirectDetails::default()
        }),
        checksum: None,
    };
    (video, direct_file)
}

fn progressive_stream_file_name(title: &str, stream_name: &str, mime: &str) -> String {
    let ext_from_name = stream_name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .filter(|ext| matches!(ext.as_str(), "mp4" | "m4v" | "webm" | "mkv" | "mov" | "ogv"));
    let ext = ext_from_name.unwrap_or_else(|| {
        let mime_base = mime.split(';').next().unwrap_or("").trim();
        if mime_base.eq_ignore_ascii_case("video/webm") {
            "webm".to_owned()
        } else if mime_base.eq_ignore_ascii_case("video/x-matroska") {
            "mkv".to_owned()
        } else if mime_base.eq_ignore_ascii_case("video/quicktime") {
            "mov".to_owned()
        } else if mime_base.eq_ignore_ascii_case("video/ogg") {
            "ogv".to_owned()
        } else {
            "mp4".to_owned()
        }
    });
    let already_has_video_ext = title
        .rsplit_once('.')
        .is_some_and(|(_, existing)| existing.eq_ignore_ascii_case(&ext));
    if already_has_video_ext {
        title.to_owned()
    } else {
        format!("{title}.{ext}")
    }
}

/// Converts an image discovered by the browser extension's bulk scanner into a `VideoInfo` and `DirectFile`.
pub fn video_for_browser_image(
    image: &crate::browser::BrowserImage,
    page_url: Option<&str>,
    store_id: Option<&str>,
    browser: Option<String>,
) -> (VideoInfo, DirectFile) {
    let ext = match image.format.trim().to_ascii_lowercase().as_str() {
        "jpeg" | "jpg" => Some("jpg"),
        "png" => Some("png"),
        "webp" => Some("webp"),
        "gif" => Some("gif"),
        "avif" => Some("avif"),
        "bmp" => Some("bmp"),
        "svg" => Some("svg"),
        "ico" => Some("ico"),
        _ => None,
    };
    let raw_name = {
        let trimmed = image.name.trim();
        if !trimmed.is_empty() {
            trimmed.to_owned()
        } else {
            reqwest::Url::parse(&image.url)
                .ok()
                .and_then(|url| {
                    url.path_segments()
                        .and_then(|mut segments| segments.rfind(|part| !part.is_empty()))
                        .map(str::to_owned)
                })
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| format!("image.{}", ext.unwrap_or("jpg")))
        }
    };
    let has_image_ext = raw_name.rsplit_once('.').is_some_and(|(_, existing)| {
        matches!(
            existing.to_ascii_lowercase().as_str(),
            "jpg" | "jpeg" | "png" | "webp" | "gif" | "avif" | "bmp" | "svg" | "ico"
        )
    });
    let with_ext = if has_image_ext {
        raw_name
    } else {
        format!("{raw_name}.{}", ext.unwrap_or("jpg"))
    };
    let file_name = {
        let safe = crate::hosts::safe_name(&with_ext);
        if safe.trim().is_empty() {
            format!("image.{}", ext.unwrap_or("jpg"))
        } else {
            safe
        }
    };
    video_for_page_file(
        &image.url,
        file_name,
        PageFileSource {
            page_url,
            store_id,
            browser,
        },
        Some(image.url.clone()),
        image.height.filter(|h| *h > 0),
    )
}

/// The page a file was found on, and the browser that showed it, if one did.
pub(crate) struct PageFileSource<'a> {
    pub page_url: Option<&'a str>,
    pub store_id: Option<&'a str>,
    pub browser: Option<String>,
}

/// A file found on a page as a download: its size is only known once it runs. `file_name` is a safe one.
pub(crate) fn video_for_page_file(
    address: &str,
    file_name: String,
    PageFileSource {
        page_url,
        store_id,
        browser,
    }: PageFileSource<'_>,
    thumbnail_url: Option<String>,
    best_height: Option<u32>,
) -> (VideoInfo, DirectFile) {
    let site = page_url
        .and_then(crate::browser::host_of)
        .or_else(|| crate::browser::host_of(address))
        .unwrap_or_else(|| "direct".to_owned());
    let from_browser = browser.is_some();
    let video_id = direct_video_id(address, &file_name);
    let direct_file = DirectFile {
        download_url: address.to_owned(),
        file_name: file_name.clone(),
        expected_size: None,
        browser,
        store_id: store_id.map(str::to_owned),
        followed_link: None,
    };
    let video = VideoInfo {
        site: site.clone(),
        site_name: site,
        video_id,
        url: address.to_owned(),
        title: file_name,
        uploader: None,
        account: None,
        duration_seconds: None,
        upload_date: None,
        thumbnail_url,
        best_height,
        post: None,
        files: Some(crate::metadata::FileContents { count: 1, bytes: 0 }),
        post_files: Vec::new(),
        shared_files: Vec::new(),
        playlist: None,
        tags: Vec::new(),
        pixiv: None,
        fanbox: None,
        links: Vec::new(),
        trackers: Vec::new(),
        direct: Some(DirectDetails {
            from_browser,
            page: page_url.map(str::to_owned),
            size_unknown: true,
            store_id: store_id.map(str::to_owned),
            ..DirectDetails::default()
        }),
        checksum: None,
    };
    (video, direct_file)
}

pub(crate) fn direct_video_id(page_or_url: &str, safe_name: &str) -> String {
    let canonical = canonical_url(page_or_url);
    let mut hasher = Sha256::new();
    hasher.update(canonical.as_bytes());
    hasher.update([0]);
    hasher.update(safe_name.as_bytes());
    hasher
        .finalize()
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn wait_for_finished_file(
    path: &Path,
    reported_size: Option<u64>,
) -> Result<Option<u64>, DownloadError> {
    for attempt in 0..20 {
        if let Ok(metadata) = fs::metadata(path)
            && metadata.is_file()
        {
            return Ok(Some(metadata.len()).or(reported_size));
        }
        if attempt < 19 {
            thread::sleep(Duration::from_millis(100));
        }
    }
    Err(DownloadError::Folder {
        path: path.display().to_string(),
        detail: "the browser's finished file isn't there anymore".to_owned(),
    })
}

fn move_adopted_file(source: &Path, destination: &Path) -> Result<PathBuf, DownloadError> {
    if same_path(source, destination) {
        return Ok(source.to_path_buf());
    }
    for attempt in 0..20 {
        match crate::relocate::move_file(source, destination) {
            Ok(moved) => return Ok(moved),
            Err(error)
                if attempt < 19
                    && (error.kind() == std::io::ErrorKind::PermissionDenied
                        || matches!(error.raw_os_error(), Some(32 | 33))) =>
            {
                thread::sleep(Duration::from_millis(100));
            }
            Err(error) => {
                return Err(DownloadError::Folder {
                    path: destination.display().to_string(),
                    detail: error.to_string(),
                });
            }
        }
    }
    unreachable!()
}

fn same_path(first: &Path, second: &Path) -> bool {
    if let (Ok(a), Ok(b)) = (fs::canonicalize(first), fs::canonicalize(second)) {
        return a == b;
    }
    first
        .to_string_lossy()
        .eq_ignore_ascii_case(&second.to_string_lossy())
}

fn direct_cookie_source(browser: Option<&str>, store_id: Option<&str>) -> Option<CookieSource> {
    CookieSource::from_parts(browser.and_then(browsers::browser_named), None, store_id)
}

#[cfg(test)]
mod tests;
