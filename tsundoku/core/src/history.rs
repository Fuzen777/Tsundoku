//! The history of every download: its tables in `tsundoku.db` (database.rs) are its source of truth, and yt-dlp's `archive.txt` is
//! rewritten from it after every change, one `<site> <id>` line per video, so yt-dlp can use it too.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::atomic_file::write_atomically;
use crate::browser::FileLink;
use crate::database::Database;
use crate::metadata::{FileContents, PostContents, VideoInfo, VideoTag};
use crate::passwords::Password;
use crate::presets::Preset;
use crate::relocate::{self, FailedMove, MovedFiles};
use crate::room;
use crate::rules::DownloadKind;
use crate::thumbnails::{self, ThumbnailJob, ThumbnailSource};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum HistoryError {
    #[error("database error: {detail}")]
    Database { detail: String },
    /// The database was made by a newer version of Tsundoku, which this one can't read safely.
    #[error("the history is from a newer version of Tsundoku (version {version})")]
    NewerVersion {
        #[ts(type = "number")]
        version: i64,
    },
    #[error("no such download")]
    NotFound,
    /// The downloaded file was moved or deleted.
    #[error("{path} isn't there anymore")]
    FileMissing { path: String },
    #[error("couldn't write archive.txt: {detail}")]
    Archive { detail: String },
    /// Windows couldn't open the file or its folder.
    #[error("couldn't open it: {detail}")]
    OpenFailed { detail: String },
    /// A file or folder name is invalid on Windows.
    #[error("{detail}")]
    InvalidName { detail: String },
    /// Renaming would overwrite an existing file or folder on disk.
    #[error("{path} already exists")]
    NameTaken { path: String },
    /// Windows couldn't rename the file or folder.
    #[error("couldn't rename {path}: {detail}")]
    RenameFailed { path: String, detail: String },
    /// Locate Files… didn't find the missing files in the folder picked.
    #[error("its files aren't in {folder}")]
    NotLocated { folder: String },
    #[error("couldn't write the export file: {detail}")]
    ExportFailed { detail: String },
}

impl From<rusqlite::Error> for HistoryError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database {
            detail: error.to_string(),
        }
    }
}

/// Where a recorded History download came from, powering the top-level Origin tabs (`All` | `Tsundoku` | `Browser` |
/// `Torrents`, `TSUN-086`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum HistoryOrigin {
    /// Regular Tsundoku downloads (`yt-dlp`, `gallery-dl`, pasted/sent links, and non-browser file hosts).
    #[default]
    Tsundoku,
    /// Downloads taken from the browser hand-over, adopted browser downloads, or captured browser video streams.
    Browser,
    /// Finished torrent downloads (`kind = 'torrent'`).
    Torrent,
}

impl HistoryOrigin {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tsundoku => "tsundoku",
            Self::Browser => "browser",
            Self::Torrent => "torrent",
        }
    }
}

/// A finished download, to record.
#[derive(Debug, Clone, PartialEq)]
pub struct NewDownload {
    pub preset: String,
    /// The file, or a post's first file.
    pub file_path: String,
    /// Every file of a post, in order, the first being `file_path`. Empty for a video.
    pub files: Vec<SavedFile>,
    pub file_size: Option<i64>,
    pub format: Option<String>,
    /// In seconds since 1970.
    pub downloaded_at: i64,
    /// Where this download originated (`Tsundoku`, `Browser`, or `Torrent`).
    pub origin: HistoryOrigin,
    /// Video or audio by its preset, a post, or a file host's files: what the history's Kind filter matches.
    pub kind: DownloadKind,
    /// For a file host's link, the paths in the share (`hosts::shared_path`) of the files it took: what
    /// `left_out_shared_files` goes by. Empty for a video or a post.
    pub share_paths: Vec<String>,
    /// What its rules matched on that the history keeps nowhere else (`RuleDetails::of`).
    pub rule_details: RuleDetails,
}

impl NewDownload {
    fn resolved_origin(&self) -> HistoryOrigin {
        if self.kind == DownloadKind::Torrent {
            HistoryOrigin::Torrent
        } else if self.origin == HistoryOrigin::Browser
            || self.rule_details.from_browser == Some(true)
        {
            HistoryOrigin::Browser
        } else {
            self.origin
        }
    }
}

/// What a download's rules matched on that the history keeps nowhere else (`downloads.rule_details`, migration 50),
/// so the rule editor's examples (`rules::examples`) match it as its rules did (TSUN-104). A value is `None` when it
/// isn't known: for a download recorded before 0.2.173 unless it was certain (see the migration), and for a video
/// whose size estimate was forgotten (`room::bytes_to_keep`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleDetails {
    /// What it takes, as `RuleSubject::size` gave it: `Some(None)` when the rules saw no size.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "known"
    )]
    pub size: Option<Option<u64>>,
    /// The page a direct file came from (`DirectDetails::page`): `Some(None)` for none.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "known"
    )]
    pub page: Option<Option<String>>,
    /// Whether it was taken from the browser (`DirectDetails::from_browser`), for the Browser source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_browser: Option<bool>,
    /// A torrent's trackers (`VideoInfo::trackers`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trackers: Option<Vec<String>>,
    /// Its tags (`VideoInfo::tags`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<VideoTag>>,
}

/// Reads a value that's there, null included, as known.
fn known<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

impl RuleDetails {
    /// What the rules see of `video` downloaded with `preset` (`RuleSubject`), as its finished download keeps it.
    pub fn of(video: &VideoInfo, preset: Option<&Preset>) -> Self {
        let direct = video.direct.as_ref();
        Self {
            size: room::bytes_to_keep(video, preset),
            page: Some(direct.and_then(|direct| direct.page.clone())),
            from_browser: Some(direct.is_some_and(|direct| direct.from_browser)),
            trackers: Some(video.trackers.clone()),
            tags: Some(video.tags.clone()),
        }
    }

    /// As `downloads.rule_details` holds it: NULL when nothing is known.
    fn to_column(&self) -> Option<String> {
        (*self != Self::default()).then(|| serde_json::to_string(self).unwrap_or_default())
    }

    /// From `downloads.rule_details`: nothing known when NULL or unreadable.
    fn from_column(text: Option<String>) -> Self {
        text.and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }
}

/// One file of a post or a file host's link, to record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedFile {
    pub path: String,
    pub size: Option<i64>,
}

/// One file of a download in the history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HistoryFile {
    /// Its place in the download, from 0: what Open File and Show in Folder name.
    pub position: u32,
    pub path: String,
    #[ts(type = "number | null")]
    pub size: Option<i64>,
    /// Whether the file is still where it was saved.
    pub exists: bool,
}

/// A download in the history.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PastDownload {
    #[ts(type = "number")]
    pub id: i64,
    /// The preset's name when it was downloaded.
    pub preset: String,
    pub file_path: String,
    #[ts(type = "number | null")]
    pub file_size: Option<i64>,
    /// Resolution and codecs, such as "1080p · avc1 + mp4a".
    pub format: Option<String>,
    /// In seconds since 1970.
    #[ts(type = "number")]
    pub downloaded_at: i64,
    /// Whether the file is still where it was saved.
    pub file_exists: bool,
    /// How many files it made: 1 for a video, every file for a post (`History::files_of` lists them).
    pub file_count: u32,
}

/// A saved mirror or alias URL recorded in `download_aliases` for a History entry (`TSUN-121`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HistoryAlias {
    pub url: String,
    pub host_name: String,
    pub kind: crate::mirrors::MirrorKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub site: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub video_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub checksum: Option<String>,
}

/// A video in the history, with its latest download.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HistoryVideo {
    #[ts(type = "number")]
    pub id: i64,
    #[serde(flatten)]
    pub video: VideoInfo,
    /// In seconds since 1970.
    #[ts(type = "number")]
    pub first_downloaded_at: i64,
    pub last_download: PastDownload,
    pub download_count: u32,
    /// The thumbnail kept in the data folder's `thumbnails\`, by its name (`thumbnails::file_name`), once made.
    pub thumbnail_file: Option<String>,
    /// Its creator's picture (a Patreon or Fanbox post's), kept in the data folder's `creator-pictures\`
    /// (`creator_pictures`), by its file name: what shows when it has no picture of its own.
    pub creator_picture: Option<String>,
    /// Saved alternate mirror / aggregator / short-link aliases for this item (`download_aliases`).
    #[serde(default)]
    pub aliases: Vec<HistoryAlias>,
}

/// One page of the history view's results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HistoryPage {
    pub videos: Vec<HistoryVideo>,
    /// How many videos match the query, across every page.
    pub total: u32,
}

/// What the files of the videos a query matches take on the disk (`History::size`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HistorySize {
    /// The files still where they were saved, together, in bytes.
    #[ts(type = "number")]
    pub bytes: u64,
    /// Recorded bytes across matching downloads: real on-disk bytes for present files plus recorded SQLite sizes for missing files (`TSUN-093`).
    #[ts(type = "number")]
    pub total_bytes: u64,
    /// How many files that is.
    pub files: u32,
    /// The files recorded that aren't where they were saved anymore, which count for nothing on disk.
    pub missing: u32,
}

/// One site or folder bucket in [`HistoryInsights`] (`TSUN-093`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HistoryStorageEntry {
    /// Filter key matching `HistoryQuery::site` or `HistoryQuery::folder`.
    pub key: String,
    /// Display label (`canonical_site` label or download folder path).
    pub label: String,
    #[ts(type = "number")]
    pub on_disk_bytes: u64,
    #[ts(type = "number")]
    pub total_bytes: u64,
    pub files: u32,
    pub missing: u32,
    pub items: u32,
}

/// Per-site and per-folder storage breakdown for a History query (`History::insights`, `TSUN-093`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HistoryInsights {
    pub by_site: Vec<HistoryStorageEntry>,
    pub by_folder: Vec<HistoryStorageEntry>,
}

/// What the history can be filtered by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HistoryFilters {
    /// Every site in the history, by name.
    pub sites: Vec<HistorySite>,
    /// Every preset a download was made with, by name.
    pub presets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HistorySite {
    /// What `HistoryQuery::site` takes.
    pub site: String,
    pub site_name: String,
}

/// Whether a video's latest download's file is still where it was saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum FileState {
    Present,
    Missing,
}

/// What the history view asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct HistoryQuery {
    /// Words that must each appear in the title or the uploader.
    pub search: Option<String>,
    /// Only downloads from this origin tab (`Tsundoku`, `Browser`, or `Torrent`).
    pub origin: Option<HistoryOrigin>,
    /// Only this site (`VideoInfo::site`).
    pub site: Option<String>,
    /// Only videos downloaded at least once with this preset.
    pub preset: Option<String>,
    /// Only videos downloaded at least once as this kind: video, audio, a post or a file host's files.
    pub kind: Option<DownloadKind>,
    /// Only videos whose latest download's file is still there, or only those where it isn't (showing File Missing).
    pub files: Option<FileState>,
    /// Only videos last downloaded at or after this time, in seconds since 1970.
    #[ts(type = "number | null")]
    pub downloaded_from: Option<i64>,
    /// Only videos last downloaded before this time, in seconds since 1970.
    #[ts(type = "number | null")]
    pub downloaded_until: Option<i64>,
    /// Only the items of this watched source (`watched`), by its ID: what its checks or its adding met.
    #[ts(type = "number | null")]
    pub watched_source: Option<i64>,
    /// Only videos downloaded into this folder, ignoring trailing separators and letter case (`TSUN-093`).
    pub folder: Option<String>,
    /// What the videos are grouped by: each group's videos come together, in the groups' order (`History::groups`),
    /// sorted within it.
    pub group: HistoryGroup,
    pub sort: HistorySort,
    pub descending: bool,
}

/// Supported file formats for History export (`TSUN-094`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum HistoryExportFormat {
    Txt,
    Csv,
}

/// One downloaded History entry shaped for TXT/CSV export (`TSUN-094`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryExportRow {
    pub title: String,
    pub uploader: Option<String>,
    pub site: String,
    pub site_name: String,
    pub origin: &'static str,
    pub kind: &'static str,
    pub preset: String,
    pub url: String,
    pub downloaded_at: i64,
    pub file_size: Option<i64>,
    pub on_disk: bool,
    pub file_path: String,
}

/// What the history view groups its videos by.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum HistoryGroup {
    #[default]
    None,
    Site,
    /// The folder the latest download's file is in (a post's first file).
    Destination,
    /// The uploader, ignoring case, those without one last.
    Uploader,
    /// The month of the latest download, in local time.
    Month,
}

/// The folder a download's file is in: its path up to the last `\` or `/`, without it. `rtrim` takes off every last
/// character found in the path's other characters, which stops at the last separator.
const DOWNLOAD_FOLDER: &str =
    r"rtrim(rtrim(d.file_path, replace(replace(d.file_path, '\', ''), '/', '')), '\/')";

/// SQL expression returning the History display label for `v`: the bare stem (`"pixiv"`, `"youtube"`, `"x"`,
/// `"bbc"`) unless another distinct `canonical_site` in `videos` shares the same stem, in which case the full
/// canonical domain (`"foo.com"`, `"foo.org"`) avoids ambiguity (`TSUN-091`).
const CANONICAL_SITE_LABEL: &str = "CASE WHEN (SELECT COUNT(DISTINCT s.canonical_site) FROM videos s WHERE s.site_stem = v.site_stem COLLATE NOCASE) > 1 \
     THEN v.canonical_site ELSE v.site_stem END";

const CANONICAL_SITE_SORT: &str = "(CASE WHEN (SELECT COUNT(DISTINCT s.canonical_site) FROM videos s WHERE s.site_stem = v.site_stem COLLATE NOCASE) > 1 \
     THEN v.canonical_site ELSE v.site_stem END) COLLATE NOCASE";

impl HistoryGroup {
    /// What tells a row's (`v`, `d`) group apart, NULL for none, and what the group is called, or None ungrouped.
    fn key_and_label(self) -> Option<(String, String)> {
        let folder = DOWNLOAD_FOLDER;
        let month = "strftime('%Y-%m', d.downloaded_at, 'unixepoch', 'localtime')";
        Some(match self {
            Self::None => return None,
            Self::Site => (
                "v.canonical_site".to_owned(),
                CANONICAL_SITE_LABEL.to_owned(),
            ),
            Self::Destination => (format!("lower({folder})"), folder.to_owned()),
            Self::Uploader => (
                "nullif(lower(v.uploader), '')".to_owned(),
                "v.uploader".to_owned(),
            ),
            Self::Month => (month.to_owned(), month.to_owned()),
        })
    }

    /// The groups' order, as ORDER BY terms over a group's key and label (expressions or columns): sites by display name
    /// (falling back to canonical key), folders by path, uploaders by name with the videos without one last, months
    /// newest first, unless the videos are sorted by when they were downloaded, oldest first.
    fn order(self, key: &str, label: &str, query: &HistoryQuery) -> Option<String> {
        Some(match self {
            Self::None => return None,
            Self::Site => format!("({label}) COLLATE NOCASE, {key}"),
            Self::Destination => key.to_owned(),
            Self::Uploader => format!("{key} IS NULL, {key}"),
            Self::Month => {
                let oldest_first = query.sort == HistorySort::Downloaded && !query.descending;
                format!("{key} {}", if oldest_first { "ASC" } else { "DESC" })
            }
        })
    }

    /// The ORDER BY terms that put a row's group first, with a comma after them, or nothing ungrouped.
    fn row_order(self, query: &HistoryQuery) -> String {
        self.key_and_label()
            .and_then(|(key, label)| self.order(&key, &label, query))
            .map(|terms| format!("{terms}, "))
            .unwrap_or_default()
    }
}

/// One of the history view's groups, in the order they come.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HistoryGroupCount {
    /// What tells it apart: the site, the folder or the uploader in lowercase, the month as YYYY-MM. `None` for the
    /// videos without an uploader.
    pub key: Option<String>,
    /// What it's called: the site's name, the folder, the uploader as one of its videos writes it, the month as
    /// YYYY-MM.
    pub label: Option<String>,
    /// How many of the query's videos it holds.
    pub count: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum HistorySort {
    Title,
    Uploader,
    Site,
    Duration,
    /// By the latest download.
    #[default]
    Downloaded,
    /// By the latest download's size.
    Size,
    /// By the latest download's preset.
    Preset,
}

impl HistorySort {
    fn column(self) -> &'static str {
        match self {
            Self::Title => "v.title COLLATE NOCASE",
            Self::Uploader => "v.uploader COLLATE NOCASE",
            Self::Site => CANONICAL_SITE_SORT,
            Self::Duration => "v.duration_seconds",
            Self::Downloaded => "d.downloaded_at",
            Self::Size => "d.file_size",
            Self::Preset => "d.preset COLLATE NOCASE",
        }
    }
}

/// The video's columns, in the order `video_from_row` reads them from 0, then the download's from `DOWNLOAD_OFFSET`.
const VIDEO_COLUMNS: &str =
    "v.id, v.site, v.site_name, v.video_id, v.url, v.title, v.uploader, v.duration_seconds,
    v.upload_date, v.thumbnail_url, v.best_height, v.first_downloaded_at, v.post_images, v.post_videos,
    v.file_count, v.file_bytes";
/// The columns `HistoryUrl::from_row` reads, of the table `videos v`.
macro_rules! history_url_columns {
    () => {
        "v.url, v.thumbnail_url, v.site, v.video_id, \
         EXISTS (SELECT 1 FROM downloads b WHERE b.video = v.id AND b.origin = 'browser')"
    };
}

macro_rules! download_columns {
    () => {
        "d.id, d.preset, d.file_path, d.file_size, d.format, d.downloaded_at, \
        (SELECT COUNT(*) FROM download_files f WHERE f.download = d.id)"
    };
}
const DOWNLOAD_COLUMNS: &str = download_columns!();
const DOWNLOAD_OFFSET: usize = 16;
/// How many columns `DOWNLOAD_COLUMNS` has.
const DOWNLOAD_WIDTH: usize = 7;
/// Each video (`v`) with its latest download (`d`), for the history view.
const VIDEOS_WITH_LATEST_DOWNLOAD: &str = "FROM videos v
    JOIN downloads d ON d.id =
        (SELECT l.id FROM downloads l WHERE l.video = v.id ORDER BY l.downloaded_at DESC, l.id DESC LIMIT 1)";

pub(crate) struct PendingDuplicateCheck<'a> {
    pub video: &'a VideoInfo,
    pub mirrors: &'a [crate::mirrors::MirrorEntry],
    pub direct_file_name: Option<&'a str>,
    pub direct_expected_size: Option<u64>,
}

pub struct History {
    database: Arc<Database>,
    archive_path: PathBuf,
    /// Where the videos' thumbnails are kept (`thumbnails`), whose files Forget deletes. None in tests that don't
    /// keep any.
    thumbnails_folder: Option<PathBuf>,
}

impl History {
    /// The history in `database`. Rewrites `archive.txt` from it, in case a crash left the two apart.
    pub fn new(database: Arc<Database>, archive_path: PathBuf) -> Result<Self, HistoryError> {
        let history = Self {
            database,
            archive_path,
            thumbnails_folder: None,
        };
        {
            let mut connection = history.database.lock();
            // The downloads last found without their file, for Only Missing Files: a temporary table, kept only
            // while the app runs, since a file can come back at any time.
            connection.execute_batch(
                "CREATE TEMP TABLE IF NOT EXISTS missing_files (download INTEGER PRIMARY KEY)",
            )?;
            backfill_canonical_sites(&mut connection)?;
            history.write_archive(&connection)?;
        }
        Ok(history)
    }

    /// Records a finished download, adding the video or refreshing its details, then rewrites `archive.txt`.
    /// Returns the download's ID.
    pub fn record(&self, video: &VideoInfo, download: &NewDownload) -> Result<i64, HistoryError> {
        self.record_opened_with(video, download, None)
    }

    /// `record`, keeping the password that opened the video's link (`None` leaves the one kept before), so Download
    /// Again opens it without asking (`password_for_link`).
    pub fn record_opened_with(
        &self,
        video: &VideoInfo,
        download: &NewDownload,
        password: Option<&Password>,
    ) -> Result<i64, HistoryError> {
        self.record_opened_with_aliases(video, download, password, &[])
    }

    /// `record_opened_with`, also persisting known mirror/aggregator/short-link aliases in `download_aliases`.
    pub fn record_opened_with_aliases(
        &self,
        video: &VideoInfo,
        download: &NewDownload,
        password: Option<&Password>,
        aliases: &[crate::mirrors::MirrorEntry],
    ) -> Result<i64, HistoryError> {
        let canonical = crate::sites::canonical_site(&video.site, &video.site_name, &video.url);
        let mut connection = self.database.lock();
        let transaction = connection.transaction()?;
        let video_row: i64 = transaction.query_row(
            "INSERT INTO videos (site, site_name, canonical_site, site_stem, video_id, url, title, uploader,
                duration_seconds, upload_date, thumbnail_url, best_height, first_downloaded_at, post_images,
                post_videos, file_count, file_bytes, password)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)
            ON CONFLICT (site, video_id) DO UPDATE SET site_name = excluded.site_name,
                canonical_site = excluded.canonical_site, site_stem = excluded.site_stem, url = excluded.url,
                title = excluded.title, uploader = excluded.uploader, duration_seconds = excluded.duration_seconds,
                upload_date = excluded.upload_date, thumbnail_url = excluded.thumbnail_url,
                best_height = excluded.best_height, post_images = excluded.post_images,
                post_videos = excluded.post_videos, file_count = excluded.file_count,
                file_bytes = excluded.file_bytes, password = coalesce(excluded.password, videos.password)
            RETURNING id",
            params![
                video.site,
                video.site_name,
                canonical.key,
                canonical.stem,
                video.video_id,
                video.url,
                video.title,
                video.uploader,
                video.duration_seconds,
                video.upload_date,
                video.thumbnail_url,
                video.best_height,
                download.downloaded_at,
                video.post.map(|post| post.images),
                video.post.map(|post| post.videos),
                video.files.map(|files| files.count),
                video.files.map(|files| files.bytes as i64),
                password.map(Password::reveal),
            ],
            |row| row.get(0),
        )?;
        let download_id: i64 = transaction.query_row(
            "INSERT INTO downloads (video, preset, file_path, file_size, format, downloaded_at, origin, kind,
                share_paths, rule_details)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10) RETURNING id",
            params![
                video_row,
                download.preset,
                download.file_path,
                download.file_size,
                download.format,
                download.downloaded_at,
                download.resolved_origin().as_str(),
                download.kind.as_str(),
                // A JSON list, which can't fail to write.
                (!download.share_paths.is_empty())
                    .then(|| serde_json::Value::from(download.share_paths.clone()).to_string()),
                download.rule_details.to_column(),
            ],
            |row| row.get(0),
        )?;
        // A post's files come in the order of the files it took, which gives each its number in the post. Files that
        // don't match them in count (the post changed since it was read) stay unnumbered, like a whole post's.
        let numbers: Vec<u32> = video
            .post_files
            .iter()
            .filter(|file| file.picked)
            .map(|file| file.number)
            .collect();
        let numbered = numbers.len() == download.files.len();
        for (position, file) in download.files.iter().enumerate() {
            transaction.execute(
                "INSERT INTO download_files (download, position, file_path, file_size, post_number)
                VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    download_id,
                    position as i64,
                    file.path,
                    file.size,
                    numbered.then(|| numbers[position]),
                ],
            )?;
        }
        if !aliases.is_empty() || video.checksum.is_some() {
            let mut upsert = transaction.prepare(
                "INSERT INTO download_aliases (video, url, canonical_url, host_name, kind, site, video_id, checksum, created_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                ON CONFLICT (video, canonical_url) DO UPDATE SET
                    host_name = excluded.host_name,
                    kind = CASE WHEN excluded.kind = 'mirror' THEN 'mirror' ELSE download_aliases.kind END,
                    site = coalesce(excluded.site, download_aliases.site),
                    video_id = coalesce(excluded.video_id, download_aliases.video_id),
                    checksum = coalesce(excluded.checksum, download_aliases.checksum)",
            )?;
            let primary_url = crate::mirrors::sanitize_url_for_storage(&video.url);
            let primary_canon = crate::mirrors::canonical_mirror_url(&primary_url);
            let primary_host =
                crate::mirrors::display_host_name(&primary_url, Some(&video.site_name));
            upsert.execute(params![
                video_row,
                primary_url,
                primary_canon,
                primary_host,
                alias_kind_name(crate::mirrors::MirrorKind::Mirror),
                video.site,
                video.video_id,
                video.checksum.as_deref().map(str::to_ascii_lowercase),
                download.downloaded_at,
            ])?;
            for alias in aliases {
                let url = crate::mirrors::sanitize_url_for_storage(&alias.url);
                let canon = crate::mirrors::canonical_mirror_url(&url);
                if canon.is_empty() {
                    continue;
                }
                let host_name = crate::mirrors::display_host_name(&url, Some(&alias.host_name));
                let checksum = alias
                    .checksum
                    .as_deref()
                    .or(video.checksum.as_deref())
                    .map(str::to_ascii_lowercase);
                upsert.execute(params![
                    video_row,
                    url,
                    canon,
                    host_name,
                    alias_kind_name(alias.kind),
                    alias.site,
                    alias.video_id,
                    checksum,
                    download.downloaded_at,
                ])?;
            }
        }
        transaction.commit()?;
        self.write_archive(&connection)?;
        Ok(download_id)
    }

    /// Keeps the link a download's file was taken from, to know it again on its page.
    pub fn keep_file_link(&self, download_id: i64, link: &str) -> Result<(), HistoryError> {
        let Some(link) = FileLink::of(link) else {
            return Ok(());
        };
        self.database.lock().execute(
            "INSERT OR IGNORE INTO file_links (video, fingerprint, address)
            SELECT video, ?2, ?3 FROM downloads WHERE id = ?1",
            params![download_id, link.fingerprint, link.address],
        )?;
        Ok(())
    }

    /// The latest download of a video, found by its site and ID: the duplicate check.
    pub fn last_download(
        &self,
        site: &str,
        video_id: &str,
    ) -> Result<Option<PastDownload>, HistoryError> {
        let download = {
            let connection = self.database.lock();
            last_download_in_videos(&connection, site, video_id)?
        };
        Ok(download.map(PastDownload::with_file_checked))
    }

    /// The title and the address the history has for a video or a post.
    pub fn title_and_link(
        &self,
        site: &str,
        video_id: &str,
    ) -> Result<Option<(String, String)>, HistoryError> {
        let connection = self.database.lock();
        Ok(connection
            .prepare_cached("SELECT title, url FROM videos WHERE site = ?1 AND video_id = ?2")?
            .query_row(params![site, video_id], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()?)
    }

    /// Alias- and mirror-aware duplicate lookup across:
    /// 1. Primary `(site, video_id)`
    /// 2. Saved `(site, video_id)` in `download_aliases` and `videos` for `video` + `mirrors`
    /// 3. Canonical URL in `download_aliases` and `videos` for `video.url` + `mirrors`
    /// 4. Host-provided checksum in `download_aliases`
    /// 5. Cross-host exact non-generic filename + exact non-zero byte size (never folding different known sizes)
    pub fn last_download_for_video(
        &self,
        video: &VideoInfo,
        mirrors: &[crate::mirrors::MirrorEntry],
    ) -> Result<Option<PastDownload>, HistoryError> {
        let download = {
            let connection = self.database.lock();
            if !has_any_downloads(&connection)? {
                return Ok(None);
            }
            let has_aliases = has_any_aliases(&connection)?;
            last_download_for_video_with(&connection, has_aliases, video, mirrors)?
        };
        Ok(download.map(PastDownload::with_file_checked))
    }

    /// Batched duplicate lookup for `PendingLinks::list`, sharing one database lock and short-circuiting on empty
    /// history/aliases, then checking file existence on disk only after releasing the lock.
    pub(crate) fn last_downloads_for_pending(
        &self,
        checks: &[Option<PendingDuplicateCheck<'_>>],
    ) -> Result<Vec<Option<PastDownload>>, HistoryError> {
        if checks.iter().all(Option::is_none) {
            return Ok(vec![None; checks.len()]);
        }
        let raw_results = {
            let connection = self.database.lock();
            if !has_any_downloads(&connection)? {
                return Ok(vec![None; checks.len()]);
            }
            let has_aliases = has_any_aliases(&connection)?;
            let mut results = Vec::with_capacity(checks.len());
            for check in checks {
                let Some(check) = check else {
                    results.push(None);
                    continue;
                };
                let hit = last_download_for_video_with(
                    &connection,
                    has_aliases,
                    check.video,
                    check.mirrors,
                )?;
                let hit = match (hit, check.direct_file_name) {
                    (Some(download), _) => Some(download),
                    (None, Some(file_name)) => find_browser_duplicate_with(
                        &connection,
                        has_aliases,
                        &check.video.url,
                        file_name,
                        check.direct_expected_size,
                    )?,
                    (None, None) => None,
                };
                results.push(hit);
            }
            results
        };
        Ok(raw_results
            .into_iter()
            .map(|hit| hit.map(PastDownload::with_file_checked))
            .collect())
    }

    /// The downloads from `site` (as the history names it, "instagram") that finished since `since`, in seconds since
    /// 1970: when each finished and how many files it made, for the hourly limit on a paced site's files.
    pub fn recent_downloads(
        &self,
        site: &str,
        since: i64,
    ) -> Result<Vec<(i64, u32)>, HistoryError> {
        let connection = self.database.lock();
        let mut statement = connection.prepare(
            "SELECT d.downloaded_at, MAX(1, (SELECT COUNT(*) FROM download_files f WHERE f.download = d.id))
            FROM downloads d JOIN videos v ON v.id = d.video
            WHERE v.site = ?1 AND d.downloaded_at >= ?2 ORDER BY d.downloaded_at",
        )?;
        let downloads = statement
            .query_map(params![site, since], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        Ok(downloads)
    }

    /// The password kept for a video downloaded before (`record_opened_with`), by its site and ID.
    pub fn password_for(
        &self,
        site: &str,
        video_id: &str,
    ) -> Result<Option<Password>, HistoryError> {
        let password: Option<String> = self
            .database
            .lock()
            .query_row(
                "SELECT password FROM videos WHERE site = ?1 AND video_id = ?2",
                params![site, video_id],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        Ok(password.and_then(Password::new))
    }

    /// The password kept for a video downloaded before whose address is exactly `url` (as Download Again gives it).
    pub fn password_for_link(&self, url: &str) -> Result<Option<Password>, HistoryError> {
        let password: Option<String> = self
            .database
            .lock()
            .query_row(
                "SELECT password FROM videos WHERE url = ?1 AND password IS NOT NULL LIMIT 1",
                [url],
                |row| row.get(0),
            )
            .optional()?;
        Ok(password.and_then(Password::new))
    }

    /// Whether a video downloaded before has this address (or a saved alias matching its canonical mirror URL).
    pub fn has_link(&self, url: &str) -> Result<bool, HistoryError> {
        let canon = crate::mirrors::canonical_mirror_url(url);
        let connection = self.database.lock();
        let found = connection.query_row(
            "SELECT EXISTS (
                SELECT 1 FROM videos v JOIN downloads d ON d.video = v.id
                WHERE v.url = ?1
                UNION
                SELECT 1 FROM download_aliases a JOIN downloads d ON d.video = a.video
                WHERE a.canonical_url = ?2
            )",
            params![url, canon],
            |row| row.get(0),
        )?;
        Ok(found)
    }

    /// Finds the newest past download matching a browser download by canonical page/URL (`canonical_url`), saved
    /// mirror alias (`download_aliases`), safe file name (`hosts::safe_name` / saved basename), and byte size when
    /// both sizes are known. For cross-host downloads with a known non-zero size and non-generic filename, also
    /// matches identical `(safe filename + exact non-zero byte size)`.
    pub fn find_browser_duplicate(
        &self,
        page_or_url: &str,
        file_name: &str,
        size: Option<u64>,
    ) -> Result<Option<PastDownload>, HistoryError> {
        let download = {
            let connection = self.database.lock();
            if !has_any_downloads(&connection)? {
                return Ok(None);
            }
            let has_aliases = has_any_aliases(&connection)?;
            find_browser_duplicate_with(&connection, has_aliases, page_or_url, file_name, size)?
        };
        Ok(download.map(PastDownload::with_file_checked))
    }

    /// The files of a post that its downloads so far left out, by their number (`PostFile::number`), in the post's
    /// order: what the strip marks Not Picked Last Time and ticks to start with. `None` when it was never downloaded,
    /// when a download took every file (or was made before numbers were kept), or when the preview didn't list its
    /// files.
    pub fn left_out_files(&self, video: &VideoInfo) -> Result<Option<Vec<u32>>, HistoryError> {
        if video.post_files.is_empty() {
            return Ok(None);
        }
        let connection = self.database.lock();
        let mut statement = connection.prepare(
            "SELECT f.post_number FROM download_files f JOIN downloads d ON d.id = f.download
            JOIN videos v ON v.id = d.video WHERE v.site = ?1 AND v.video_id = ?2",
        )?;
        let taken: Vec<Option<u32>> = statement
            .query_map(params![video.site, video.video_id], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        if taken.is_empty() || taken.contains(&None) {
            return Ok(None);
        }
        let left_out: Vec<u32> = video
            .post_files
            .iter()
            .map(|file| file.number)
            .filter(|number| !taken.contains(&Some(*number)))
            .collect();
        Ok((!left_out.is_empty()).then_some(left_out))
    }

    /// Of these posts, by site and ID, those whose downloads took only some of their images and videos, and how many.
    /// Left out: a post taken whole, and one whose downloads can't say, made before its files' numbers were kept or
    /// with files that didn't match its list.
    pub fn partly_taken(
        &self,
        posts: &[(String, String)],
    ) -> Result<HashMap<(String, String), PartlyTaken>, HistoryError> {
        let mut by_site: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (site, video_id) in posts {
            by_site.entry(site).or_default().push(video_id);
        }
        let connection = self.database.lock();
        /// The numbers of the files taken, `None` once a download can't say which it took.
        type Taken = Option<HashSet<u32>>;
        let mut found: HashMap<(String, String), (u32, Taken)> = HashMap::new();
        for (site, mut ids) in by_site {
            ids.sort_unstable();
            ids.dedup();
            for chunk in ids.chunks(400) {
                let places: Vec<String> =
                    (0..chunk.len()).map(|at| format!("?{}", at + 2)).collect();
                let mut statement = connection.prepare(&format!(
                    "SELECT v.video_id, v.post_images + coalesce(v.post_videos, 0), f.post_number, f.file_path
                    FROM videos v JOIN downloads d ON d.video = v.id LEFT JOIN download_files f ON f.download = d.id
                    WHERE v.site = ?1 AND v.video_id IN ({}) AND v.post_images IS NOT NULL",
                    places.join(", ")
                ))?;
                let values = std::iter::once(site).chain(chunk.iter().copied());
                let mut rows = statement.query(params_from_iter(values))?;
                while let Some(row) = rows.next()? {
                    let total: u32 = row.get(1)?;
                    let number: Option<u32> = row.get(2)?;
                    let path: Option<String> = row.get(3)?;
                    let (_, taken) = found
                        .entry((site.to_owned(), row.get(0)?))
                        .or_insert_with(|| (total, Some(HashSet::new())));
                    match (number, taken.as_mut()) {
                        (None, _) => *taken = None,
                        (Some(number), Some(numbers))
                            if path.is_none_or(|path| counts_in_post(&path)) =>
                        {
                            numbers.insert(number);
                        }
                        _ => {}
                    }
                }
            }
        }
        Ok(found
            .into_iter()
            .filter_map(|(post, (total, taken))| {
                let taken = u32::try_from(taken?.len()).ok()?;
                (taken < total).then_some((post, PartlyTaken { taken, total }))
            })
            .collect())
    }

    /// The files of a shared folder that its downloads so far didn't take, by their place in `video.shared_files`
    /// (from 0): what the list marks Not Downloaded and ticks to start with. `None` when it was never downloaded, when
    /// a download was made before share paths were kept (downloads took the whole folder then), when nothing is left
    /// out, or when the link lists no files.
    pub fn left_out_shared_files(
        &self,
        video: &VideoInfo,
    ) -> Result<Option<Vec<u32>>, HistoryError> {
        if video.shared_files.is_empty() {
            return Ok(None);
        }
        let downloads: Vec<Option<String>> = {
            let connection = self.database.lock();
            let mut statement = connection.prepare(
                "SELECT d.share_paths FROM downloads d JOIN videos v ON v.id = d.video
                WHERE v.site = ?1 AND v.video_id = ?2",
            )?;
            statement
                .query_map(params![video.site, video.video_id], |row| row.get(0))?
                .collect::<Result<_, _>>()?
        };
        if downloads.is_empty() || downloads.contains(&None) {
            return Ok(None);
        }
        let mut taken: HashSet<String> = HashSet::new();
        for paths in downloads.iter().flatten() {
            // A list this version wrote; one it can't read counts as a whole folder, as a download from before does.
            let Ok(paths) = serde_json::from_str::<Vec<String>>(paths) else {
                return Ok(None);
            };
            taken.extend(paths);
        }
        let left_out: Vec<u32> = video
            .shared_files
            .iter()
            .enumerate()
            .filter(|(_, file)| !taken.contains(&file.path))
            .map(|(index, _)| u32::try_from(index).unwrap_or(u32::MAX))
            .collect();
        Ok((!left_out.is_empty()).then_some(left_out))
    }

    /// Every download of a video in the history, newest first.
    pub fn downloads_of(&self, video_row: i64) -> Result<Vec<PastDownload>, HistoryError> {
        let downloads: Vec<PastDownload> = {
            let connection = self.database.lock();
            let mut statement = connection.prepare(&format!(
                "SELECT {DOWNLOAD_COLUMNS} FROM downloads d WHERE d.video = ?1 ORDER BY d.downloaded_at DESC, d.id DESC"
            ))?;
            statement
                .query_map([video_row], |row| download_from_row(row, 0))?
                .collect::<Result<_, _>>()?
        };
        Ok(downloads
            .into_iter()
            .map(PastDownload::with_file_checked)
            .collect())
    }

    /// One page of the videos matching the query, each with its latest download, from the `offset`th on, and how
    /// many match in all. Whether each file is still there is checked for this page's videos only, once the database
    /// is free again. With `files`, the first page checks every video the other filters take (`note_missing`),
    /// and the pages after it go by that.
    pub fn page(
        &self,
        query: &HistoryQuery,
        offset: u32,
        limit: u32,
    ) -> Result<HistoryPage, HistoryError> {
        if query.files.is_some() && offset == 0 {
            self.note_missing(query)?;
        }
        let (filter, mut values) = filter_of(query);
        let direction = if query.descending { "DESC" } else { "ASC" };
        let (videos, total): (Vec<HistoryVideo>, u32) = {
            let connection = self.database.lock();
            let total = connection.query_row(
                &format!("SELECT COUNT(*) {VIDEOS_WITH_LATEST_DOWNLOAD} {filter}"),
                params_from_iter(&values),
                |row| row.get(0),
            )?;
            values.push(Value::Integer(limit.into()));
            values.push(Value::Integer(offset.into()));
            let mut statement = connection.prepare(&format!(
                "SELECT {VIDEO_COLUMNS}, {DOWNLOAD_COLUMNS}, (SELECT COUNT(*) FROM downloads c WHERE c.video = v.id),
                    nullif(v.thumbnail_file, ''),
                    (SELECT p.file FROM creator_posts cp
                        JOIN creator_pictures p ON p.site = cp.site AND p.creator = cp.creator
                        WHERE cp.site = v.site AND cp.video_id = v.video_id)
                {VIDEOS_WITH_LATEST_DOWNLOAD}
                {filter}
                ORDER BY {groups}{column} {direction}, d.downloaded_at DESC, v.id DESC
                LIMIT ?{limit} OFFSET ?{offset}",
                groups = query.group.row_order(query),
                column = query.sort.column(),
                limit = values.len() - 1,
                offset = values.len(),
            ))?;
            let mut videos: Vec<HistoryVideo> = statement
                .query_map(params_from_iter(&values), |row| {
                    Ok(HistoryVideo {
                        id: row.get(0)?,
                        video: video_from_row(row)?,
                        first_downloaded_at: row.get(11)?,
                        last_download: download_from_row(row, DOWNLOAD_OFFSET)?,
                        download_count: row.get(DOWNLOAD_OFFSET + DOWNLOAD_WIDTH)?,
                        thumbnail_file: row.get(DOWNLOAD_OFFSET + DOWNLOAD_WIDTH + 1)?,
                        creator_picture: row.get(DOWNLOAD_OFFSET + DOWNLOAD_WIDTH + 2)?,
                        aliases: Vec::new(),
                    })
                })?
                .collect::<Result<_, _>>()?;
            if !videos.is_empty() {
                let mut aliases_by_video = load_aliases_for(&connection, &videos)?;
                for video in &mut videos {
                    if let Some(aliases) = aliases_by_video.remove(&video.id) {
                        video.aliases = aliases;
                    }
                }
            }
            (videos, total)
        };
        let videos = videos
            .into_iter()
            .map(|video| HistoryVideo {
                last_download: video.last_download.with_file_checked(),
                ..video
            })
            .collect();
        Ok(HistoryPage { videos, total })
    }

    /// The IDs of every video matching the query, in its order: what ticking them all in the history view ticks.
    pub fn ids(&self, query: &HistoryQuery) -> Result<Vec<i64>, HistoryError> {
        if query.files.is_some() {
            self.note_missing(query)?;
        }
        let (filter, values) = filter_of(query);
        let connection = self.database.lock();
        let mut statement = connection.prepare(&format!(
            "SELECT v.id {VIDEOS_WITH_LATEST_DOWNLOAD} {filter}
            ORDER BY {groups}{column} {direction}, d.downloaded_at DESC, v.id DESC",
            groups = query.group.row_order(query),
            column = query.sort.column(),
            direction = if query.descending { "DESC" } else { "ASC" },
        ))?;
        let ids = statement
            .query_map(params_from_iter(&values), |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(ids)
    }

    /// Exports rows matching `query` (or the selected `ids` when `Some`, still in `query`'s sort order) without
    /// requiring UI page loads.
    pub fn export_rows(
        &self,
        query: &HistoryQuery,
        ids: Option<&[i64]>,
    ) -> Result<Vec<HistoryExportRow>, HistoryError> {
        if let Some([]) = ids {
            return Ok(Vec::new());
        }
        if ids.is_none() && query.files.is_some() {
            self.note_missing(query)?;
        }
        struct RawRow {
            title: String,
            uploader: Option<String>,
            site: String,
            site_name: String,
            origin_raw: String,
            kind_raw: String,
            preset: String,
            url: String,
            downloaded_at: i64,
            file_size: Option<i64>,
            file_path: String,
            rule_details: RuleDetails,
        }
        let raw_rows: Vec<RawRow> = {
            let mut connection = self.database.lock();
            let (filter, values) = if let Some(ids) = ids {
                let transaction = connection.transaction()?;
                transaction.execute_batch(
                    "CREATE TEMP TABLE IF NOT EXISTS temp.export_ids (id INTEGER PRIMARY KEY);
                     DELETE FROM temp.export_ids;",
                )?;
                {
                    let mut insert = transaction
                        .prepare("INSERT OR IGNORE INTO temp.export_ids (id) VALUES (?1)")?;
                    for id in ids {
                        insert.execute([id])?;
                    }
                }
                transaction.commit()?;
                (
                    "WHERE v.id IN (SELECT id FROM temp.export_ids)".to_owned(),
                    Vec::new(),
                )
            } else {
                filter_of(query)
            };
            let mut statement = connection.prepare(&format!(
                "SELECT v.title, v.uploader, v.site, v.site_name, d.origin, d.kind, d.preset, v.url,
                        d.downloaded_at, d.file_size, d.file_path, d.rule_details
                {VIDEOS_WITH_LATEST_DOWNLOAD} {filter}
                ORDER BY {groups}{column} {direction}, d.downloaded_at DESC, v.id DESC",
                groups = query.group.row_order(query),
                column = query.sort.column(),
                direction = if query.descending { "DESC" } else { "ASC" },
            ))?;
            statement
                .query_map(params_from_iter(&values), |row| {
                    Ok(RawRow {
                        title: row.get(0)?,
                        uploader: row.get(1)?,
                        site: row.get(2)?,
                        site_name: row.get(3)?,
                        origin_raw: row.get(4)?,
                        kind_raw: row.get(5)?,
                        preset: row.get(6)?,
                        url: row.get(7)?,
                        downloaded_at: row.get(8)?,
                        file_size: row.get(9)?,
                        file_path: row.get(10)?,
                        rule_details: RuleDetails::from_column(row.get(11)?),
                    })
                })?
                .collect::<Result<_, _>>()?
        };

        let existing = files_present(
            &raw_rows
                .iter()
                .map(|row| row.file_path.clone())
                .collect::<Vec<_>>(),
        );
        Ok(raw_rows
            .into_iter()
            .zip(existing)
            .map(|(row, on_disk)| {
                let (origin, kind) =
                    export_origin_and_kind(&row.kind_raw, &row.origin_raw, &row.rule_details);
                HistoryExportRow {
                    title: row.title,
                    uploader: row.uploader,
                    site: row.site,
                    site_name: row.site_name,
                    origin,
                    kind,
                    preset: row.preset,
                    url: row.url,
                    downloaded_at: row.downloaded_at,
                    file_size: row.file_size,
                    on_disk,
                    file_path: row.file_path,
                }
            })
            .collect())
    }

    /// Deduplicated item URLs matching `query` (or `ids` when `Some`) in query order.
    pub fn export_links(
        &self,
        query: &HistoryQuery,
        ids: Option<&[i64]>,
    ) -> Result<Vec<String>, HistoryError> {
        let rows = self.export_rows(query, ids)?;
        Ok(dedup_export_urls(&rows))
    }

    /// Writes exported History URLs (TXT) or metadata (RFC 4180 CSV with UTF-8 BOM) atomically to `path` and returns
    /// the number of exported lines/items.
    pub fn export_to_file(
        &self,
        query: &HistoryQuery,
        ids: Option<&[i64]>,
        format: HistoryExportFormat,
        path: &Path,
    ) -> Result<u32, HistoryError> {
        let rows = self.export_rows(query, ids)?;
        let (content, count) = match format {
            HistoryExportFormat::Txt => format_export_txt(&rows),
            HistoryExportFormat::Csv => format_export_csv(&rows),
        };
        write_atomically(path, content.as_bytes()).map_err(|error| HistoryError::ExportFailed {
            detail: error.to_string(),
        })?;
        Ok(count)
    }

    /// The query's groups, in the order `page` gives their videos, each with how many it holds; none ungrouped. A
    /// group's first video is at the sum of the counts before it, which the view's sidebar goes to.
    pub fn groups(&self, query: &HistoryQuery) -> Result<Vec<HistoryGroupCount>, HistoryError> {
        let Some((key, label)) = query.group.key_and_label() else {
            return Ok(Vec::new());
        };
        if query.files.is_some() {
            self.note_missing(query)?;
        }
        let order = query
            .group
            .order("group_key", "group_label", query)
            .unwrap_or_default();
        let label_expr = if query.group == HistoryGroup::Site {
            label
        } else {
            format!("MIN({label})")
        };
        let (filter, values) = filter_of(query);
        let connection = self.database.lock();
        let mut statement = connection.prepare(&format!(
            "SELECT {key} AS group_key, {label_expr} AS group_label, COUNT(*)
            {VIDEOS_WITH_LATEST_DOWNLOAD} {filter}
            GROUP BY group_key ORDER BY {order}"
        ))?;
        let groups = statement
            .query_map(params_from_iter(&values), |row| {
                Ok(HistoryGroupCount {
                    key: row.get(0)?,
                    label: row.get(1)?,
                    count: row.get(2)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(groups)
    }

    /// What the videos matching the query take on the disk: every file their downloads made (each download, not only
    /// the latest, and every file of a post or a shared folder) that's still where it was saved, each path counted
    /// once, plus recorded sizes for missing files (`total_bytes`). The disk is asked once the database is free, a
    /// folder at a time (`probe_file_lengths`).
    pub fn size(&self, query: &HistoryQuery) -> Result<HistorySize, HistoryError> {
        let rows = self.matching_file_rows(query)?;
        let mut unique: HashMap<String, (String, Option<u64>)> = HashMap::new();
        for row in rows {
            let key = row.file_path.to_lowercase();
            let recorded = non_negative_size(row.file_size);
            unique
                .entry(key)
                .and_modify(|(_, existing)| *existing = max_recorded(*existing, recorded))
                .or_insert((row.file_path, recorded));
        }
        let paths: Vec<String> = unique.values().map(|(path, _)| path.clone()).collect();
        let probed = probe_file_lengths(&paths);
        let mut size = HistorySize::default();
        for (key, (_, recorded)) in unique {
            match probed.get(&key).copied().flatten() {
                Some(length) => {
                    size.bytes += length;
                    size.total_bytes += length;
                    size.files += 1;
                }
                None => {
                    size.total_bytes += recorded.unwrap_or(0);
                    size.missing += 1;
                }
            }
        }
        Ok(size)
    }

    /// Storage breakdown by sanitized site and by download folder for videos matching `query` (`TSUN-093`).
    pub fn insights(&self, query: &HistoryQuery) -> Result<HistoryInsights, HistoryError> {
        let rows = self.matching_file_rows(query)?;
        let mut unique_paths: HashMap<String, String> = HashMap::new();
        for row in &rows {
            unique_paths
                .entry(row.file_path.to_lowercase())
                .or_insert_with(|| row.file_path.clone());
        }
        let paths: Vec<String> = unique_paths.into_values().collect();
        let probed = probe_file_lengths(&paths);

        let mut by_site: HashMap<String, StorageBucketAccumulator> = HashMap::new();
        let mut by_folder: HashMap<String, StorageBucketAccumulator> = HashMap::new();

        for row in rows {
            let recorded = non_negative_size(row.file_size);
            let file_key = row.file_path.to_lowercase();
            by_site
                .entry(row.canonical_site)
                .or_insert_with(|| StorageBucketAccumulator::new(row.site_label))
                .record(row.video_id, &file_key, recorded);

            if let Some((folder_key, folder_label)) = folder_key_and_label(&row.file_path) {
                by_folder
                    .entry(folder_key)
                    .or_insert_with(|| StorageBucketAccumulator::new(folder_label))
                    .record(row.video_id, &file_key, recorded);
            }
        }

        let mut site_entries: Vec<HistoryStorageEntry> = by_site
            .into_iter()
            .map(|(key, bucket)| bucket.into_entry(key, &probed))
            .collect();
        let mut folder_entries: Vec<HistoryStorageEntry> = by_folder
            .into_iter()
            .map(|(key, bucket)| bucket.into_entry(key, &probed))
            .collect();
        sort_storage_entries(&mut site_entries);
        sort_storage_entries(&mut folder_entries);

        Ok(HistoryInsights {
            by_site: site_entries,
            by_folder: folder_entries,
        })
    }

    fn matching_file_rows(
        &self,
        query: &HistoryQuery,
    ) -> Result<Vec<MatchingFileRow>, HistoryError> {
        if query.files.is_some() {
            self.note_missing(query)?;
        }
        let (filter, values) = filter_of(query);
        let connection = self.database.lock();
        let mut statement = connection.prepare(&format!(
            "WITH shown AS (SELECT v.id, v.canonical_site, {CANONICAL_SITE_LABEL} AS site_label {VIDEOS_WITH_LATEST_DOWNLOAD} {filter})
            SELECT s.id, s.canonical_site, s.site_label, f.file_path, f.file_size
            FROM shown s
            JOIN downloads a ON a.video = s.id
            JOIN download_files f ON f.download = a.id
            UNION ALL
            SELECT s.id, s.canonical_site, s.site_label, a.file_path, a.file_size
            FROM shown s
            JOIN downloads a ON a.video = s.id
            WHERE NOT EXISTS (SELECT 1 FROM download_files f WHERE f.download = a.id)"
        ))?;
        let rows = statement
            .query_map(params_from_iter(&values), |row| {
                Ok(MatchingFileRow {
                    video_id: row.get(0)?,
                    canonical_site: row.get(1)?,
                    site_label: row.get(2)?,
                    file_path: row.get(3)?,
                    file_size: row.get(4)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// Notes, in `missing_files`, which of the videos the query's other filters take have lost their latest
    /// download's file. The disk is asked for each, several at a time, once the database is free.
    fn note_missing(&self, query: &HistoryQuery) -> Result<(), HistoryError> {
        let others = HistoryQuery {
            files: None,
            ..query.clone()
        };
        let (filter, values) = filter_of(&others);
        let candidates: Vec<(i64, String)> = {
            let connection = self.database.lock();
            let mut statement = connection.prepare(&format!(
                "SELECT d.id, d.file_path {VIDEOS_WITH_LATEST_DOWNLOAD} {filter}"
            ))?;
            statement
                .query_map(params_from_iter(&values), |row| {
                    Ok((row.get(0)?, row.get(1)?))
                })?
                .collect::<Result<_, _>>()?
        };
        let missing = missing_files(&candidates);
        let mut connection = self.database.lock();
        let transaction = connection.transaction()?;
        transaction.execute("DELETE FROM temp.missing_files", [])?;
        {
            let mut insert =
                transaction.prepare("INSERT INTO temp.missing_files (download) VALUES (?1)")?;
            for download in missing {
                insert.execute([download])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    /// The files of the videos' latest downloads that are still there, for showing them in their folders: a post's
    /// first file stands for it, as on its row.
    pub fn latest_files(&self, video_rows: &[i64]) -> Result<Vec<PathBuf>, HistoryError> {
        let paths: Vec<String> = {
            let connection = self.database.lock();
            let mut statement = connection.prepare(&format!(
                "SELECT d.file_path {VIDEOS_WITH_LATEST_DOWNLOAD} WHERE v.id = ?1"
            ))?;
            let mut paths = Vec::new();
            for video_row in video_rows {
                if let Some(path) = statement
                    .query_row([video_row], |row| row.get(0))
                    .optional()?
                {
                    paths.push(path);
                }
            }
            paths
        };
        Ok(paths
            .into_iter()
            .map(PathBuf::from)
            .filter(|path| path.exists())
            .collect())
    }

    /// The sites and presets in the history, for the history view's filters.
    pub fn filters(&self) -> Result<HistoryFilters, HistoryError> {
        let connection = self.database.lock();
        let mut sites = connection.prepare(&format!(
            "SELECT v.canonical_site, {CANONICAL_SITE_LABEL} AS label
            FROM (SELECT DISTINCT canonical_site, site_stem FROM videos) v
            ORDER BY label COLLATE NOCASE, v.canonical_site"
        ))?;
        let sites = sites
            .query_map([], |row| {
                Ok(HistorySite {
                    site: row.get(0)?,
                    site_name: row.get(1)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let mut presets = connection
            // A post's download has no preset.
            .prepare("SELECT DISTINCT preset FROM downloads WHERE preset <> '' ORDER BY preset COLLATE NOCASE")?;
        let presets = presets
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(HistoryFilters { sites, presets })
    }

    /// Where a download's file was saved, if it's still there.
    pub fn download_path(&self, download_id: i64) -> Result<PathBuf, HistoryError> {
        let connection = self.database.lock();
        let path: String = connection
            .query_row(
                "SELECT file_path FROM downloads WHERE id = ?1",
                [download_id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(HistoryError::NotFound)?;
        let path = PathBuf::from(path);
        if path.exists() {
            Ok(path)
        } else {
            Err(HistoryError::FileMissing {
                path: path.display().to_string(),
            })
        }
    }

    /// Resolves the best path to open for **Open File** (or double-click) on a completed download: delegates to
    /// `primary_file::choose_open_target` across all existing files of the download (returning the extracted/common
    /// folder if ambiguous or support-only) while leaving `download_path` untouched for existence checks and Show in Folder.
    pub fn open_target(&self, download_id: i64) -> Result<PathBuf, HistoryError> {
        let connection = self.database.lock();
        let (primary_path, title): (String, String) = connection
            .query_row(
                "SELECT d.file_path, v.title
                FROM downloads d
                JOIN videos v ON v.id = d.video
                WHERE d.id = ?1",
                [download_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?
            .ok_or(HistoryError::NotFound)?;

        let mut statement = connection.prepare(
            "SELECT file_path, file_size FROM download_files WHERE download = ?1 ORDER BY position",
        )?;
        let rows: Vec<(String, Option<i64>)> = statement
            .query_map([download_id], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        drop(statement);
        drop(connection);

        let candidates: Vec<crate::primary_file::CandidateFile> = if rows.is_empty() {
            let path = PathBuf::from(&primary_path);
            if path.is_file() {
                vec![crate::primary_file::CandidateFile { path, size: None }]
            } else {
                Vec::new()
            }
        } else {
            rows.into_iter()
                .filter_map(|(path, size)| {
                    let path = PathBuf::from(path);
                    path.is_file()
                        .then_some(crate::primary_file::CandidateFile {
                            path,
                            size: size.and_then(|s| u64::try_from(s).ok()),
                        })
                })
                .collect()
        };

        if candidates.is_empty() {
            let path = PathBuf::from(&primary_path);
            if path.exists() {
                return Ok(path);
            }
            return Err(HistoryError::FileMissing { path: primary_path });
        }

        let fallback = Path::new(&primary_path).parent();
        Ok(
            crate::primary_file::choose_open_target(&candidates, Some(&title), fallback)
                .unwrap_or_else(|| PathBuf::from(primary_path)),
        )
    }

    /// Every file of a download, in order, and whether each is still there. A video's download has one.
    pub fn files_of(&self, download_id: i64) -> Result<Vec<HistoryFile>, HistoryError> {
        let connection = self.database.lock();
        let mut statement = connection.prepare(
            "SELECT position, file_path, file_size FROM download_files WHERE download = ?1 ORDER BY position",
        )?;
        let mut files: Vec<HistoryFile> = statement
            .query_map([download_id], |row| {
                let path: String = row.get(1)?;
                Ok(HistoryFile {
                    position: row.get(0)?,
                    exists: Path::new(&path).exists(),
                    path,
                    size: row.get(2)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        if files.is_empty() {
            let (path, size): (String, Option<i64>) = connection
                .query_row(
                    "SELECT file_path, file_size FROM downloads WHERE id = ?1",
                    [download_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?
                .ok_or(HistoryError::NotFound)?;
            files.push(HistoryFile {
                position: 0,
                exists: Path::new(&path).exists(),
                path,
                size,
            });
        }
        Ok(files)
    }

    /// Where one file of a download was saved, if it's still there: `position` from `files_of`.
    pub fn file_path(&self, download_id: i64, position: u32) -> Result<PathBuf, HistoryError> {
        let files = self.files_of(download_id)?;
        let file = files
            .into_iter()
            .find(|file| file.position == position)
            .ok_or(HistoryError::NotFound)?;
        if file.exists {
            Ok(PathBuf::from(file.path))
        } else {
            Err(HistoryError::FileMissing { path: file.path })
        }
    }

    /// History's Move Files…: moves into `target` every file the videos' downloads made that's still there, each
    /// download's files keeping their places inside the folder that holds them all (`relocate`), and records where
    /// they went. A file that can't be moved stays, and the rest still go.
    pub fn move_files(
        &self,
        video_rows: &[i64],
        target: &Path,
    ) -> Result<MovedFiles, HistoryError> {
        let recorded: Vec<(i64, Option<i64>, String)> = {
            let connection = self.database.lock();
            let mut statement = connection.prepare(
                "SELECT d.id, f.position, f.file_path
                FROM downloads d JOIN download_files f ON f.download = d.id
                WHERE d.video = ?1
                UNION ALL
                SELECT d.id, NULL, d.file_path FROM downloads d
                WHERE d.video = ?1 AND NOT EXISTS (SELECT 1 FROM download_files f WHERE f.download = d.id)",
            )?;
            let mut recorded = Vec::new();
            for video_row in video_rows {
                let rows = statement.query_map([video_row], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                })?;
                for row in rows {
                    recorded.push(row?);
                }
            }
            recorded
        };
        let (outcome, _) = self.move_recorded_files(recorded, target, &HashMap::new())?;
        Ok(outcome)
    }

    /// Moves into `target` every file belonging to the given history `download_ids` (used when moving a Package's
    /// finished downloads), keeping paths relative to each item's known source folder in `base_folders` when possible.
    /// Returns `(outcome, updated_primary_paths)` keyed by `download_id`.
    pub fn move_download_files(
        &self,
        download_ids: &[i64],
        target: &Path,
        base_folders: &HashMap<i64, PathBuf>,
    ) -> Result<(MovedFiles, HashMap<i64, String>), HistoryError> {
        let recorded: Vec<(i64, Option<i64>, String)> = {
            let connection = self.database.lock();
            let mut statement = connection.prepare(
                "SELECT d.id, f.position, f.file_path
                FROM downloads d JOIN download_files f ON f.download = d.id
                WHERE d.id = ?1
                UNION ALL
                SELECT d.id, NULL, d.file_path FROM downloads d
                WHERE d.id = ?1 AND NOT EXISTS (SELECT 1 FROM download_files f WHERE f.download = d.id)",
            )?;
            let mut recorded = Vec::new();
            for download_id in download_ids {
                let rows = statement.query_map([download_id], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                })?;
                for row in rows {
                    recorded.push(row?);
                }
            }
            recorded
        };
        self.move_recorded_files(recorded, target, base_folders)
    }

    fn move_recorded_files(
        &self,
        recorded: Vec<(i64, Option<i64>, String)>,
        target: &Path,
        base_folders: &HashMap<i64, PathBuf>,
    ) -> Result<(MovedFiles, HashMap<i64, String>), HistoryError> {
        let mut outcome = MovedFiles::default();
        let mut moves = Vec::new();
        let mut moved_downloads = Vec::new();
        let mut downloads: Vec<i64> = recorded.iter().map(|(download, _, _)| *download).collect();
        downloads.dedup();
        for download in downloads {
            let files: Vec<_> = recorded
                .iter()
                .filter(|(of, _, _)| *of == download)
                .collect();
            let paths: Vec<PathBuf> = files
                .iter()
                .map(|(_, _, path)| PathBuf::from(path))
                .collect();
            let Some(common) = relocate::common_folder(&paths) else {
                continue;
            };
            let base = base_folders.get(&download).map(PathBuf::as_path);
            for ((_, position, old), path) in files.into_iter().zip(&paths) {
                if !path.exists() {
                    outcome.missing += 1;
                    continue;
                }
                let destination = base
                    .and_then(|from| relocate::moved_within(path, from, target))
                    .unwrap_or_else(|| relocate::destination_of(path, &common, target));
                if destination == *path {
                    continue;
                }
                match relocate::move_file(path, &destination) {
                    Ok(new) => {
                        outcome.moved += 1;
                        moves.push((download, *position, old.clone(), new.display().to_string()));
                        if !moved_downloads.contains(&download) {
                            moved_downloads.push(download);
                        }
                    }
                    Err(error) => outcome.failed.push(FailedMove {
                        path: old.clone(),
                        reason: error.to_string(),
                    }),
                }
            }
        }

        let mut updated_paths = HashMap::new();
        let mut connection = self.database.lock();
        let transaction = connection.transaction()?;
        for (download, position, old, new) in &moves {
            if let Some(position) = position {
                transaction.execute(
                    "UPDATE download_files SET file_path = ?3 WHERE download = ?1 AND position = ?2",
                    params![download, position, new],
                )?;
            }
            transaction.execute(
                "UPDATE downloads SET file_path = ?3 WHERE id = ?1 AND file_path = ?2",
                params![download, old, new],
            )?;
        }
        for download in moved_downloads {
            if let Ok(path) = transaction.query_row(
                "SELECT file_path FROM downloads WHERE id = ?1",
                [download],
                |row| row.get::<_, String>(0),
            ) {
                updated_paths.insert(download, path);
            }
        }
        transaction.commit()?;
        Ok((outcome, updated_paths))
    }

    /// History's Locate Files…, for an item whose files were moved outside Tsundoku: `folder` is where they are now,
    /// the folder that held them all (or, for files in a folder of their own, that folder's parent). Each download of
    /// the item with a file missing is found there when every one of its files is there, keeping its place in that
    /// folder, and its paths follow; a download with every file where it was is left alone. How many downloads were
    /// found; `NotLocated` when none of those missing a file was.
    pub fn locate_files(&self, video_row: i64, folder: &Path) -> Result<u32, HistoryError> {
        let recorded: Vec<(i64, Vec<PathBuf>)> = {
            let connection = self.database.lock();
            let mut downloads = connection.prepare("SELECT id FROM downloads WHERE video = ?1")?;
            let ids: Vec<i64> = downloads
                .query_map([video_row], |row| row.get(0))?
                .collect::<Result<_, _>>()?;
            drop(downloads);
            drop(connection);
            let mut recorded = Vec::new();
            for id in ids {
                let paths = self
                    .files_of(id)?
                    .into_iter()
                    .map(|file| PathBuf::from(file.path))
                    .collect();
                recorded.push((id, paths));
            }
            recorded
        };
        let mut missing_any = false;
        let mut found = 0;
        for (download, paths) in recorded {
            if paths.iter().all(|path| path.exists()) {
                continue;
            }
            missing_any = true;
            let Some(common) = relocate::common_folder(&paths) else {
                continue;
            };
            let mut candidates = vec![folder.to_path_buf()];
            if let Some(name) = common.file_name() {
                candidates.push(folder.join(name));
            }
            let located = candidates.into_iter().find(|candidate| {
                paths
                    .iter()
                    .all(|path| relocate::destination_of(path, &common, candidate).is_file())
            });
            if let Some(located) = located {
                self.files_moved(download, &common, &located)?;
                found += 1;
            }
        }
        if missing_any && found == 0 {
            return Err(HistoryError::NotLocated {
                folder: folder.display().to_string(),
            });
        }
        Ok(found)
    }

    /// Records that a download's files moved from one folder to another by Tsundoku itself (a torrent's, moved once
    /// started or found elsewhere by Locate Files…): each path recorded inside `from` is recorded inside `to` instead,
    /// keeping its place there; the others stay as they were. Letter case aside, as Windows compares paths.
    pub fn files_moved(
        &self,
        download_id: i64,
        from: &Path,
        to: &Path,
    ) -> Result<(), HistoryError> {
        let mut connection = self.database.lock();
        let transaction = connection.transaction()?;
        let recorded: Vec<(Option<i64>, String)> = {
            let mut statement = transaction.prepare(
                "SELECT position, file_path FROM download_files WHERE download = ?1
                UNION ALL
                SELECT NULL, file_path FROM downloads WHERE id = ?1",
            )?;
            let rows = statement.query_map([download_id], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect::<Result<_, _>>()?
        };
        for (position, old) in recorded {
            let Some(new) = relocate::moved_within(Path::new(&old), from, to) else {
                continue;
            };
            let new = new.display().to_string();
            match position {
                Some(position) => transaction.execute(
                    "UPDATE download_files SET file_path = ?3 WHERE download = ?1 AND position = ?2",
                    params![download_id, position, new],
                )?,
                None => transaction.execute(
                    "UPDATE downloads SET file_path = ?2 WHERE id = ?1",
                    params![download_id, new],
                )?,
            };
        }
        transaction.commit()?;
        Ok(())
    }

    /// Updates a video's title in History for the video associated with `download_id` (used when a finished torrent
    /// is renamed while preserving its `site`, `video_id`, and `archive.txt`).
    pub fn rename_video_title(
        &self,
        download_id: i64,
        new_title: &str,
    ) -> Result<(), HistoryError> {
        self.database.lock().execute(
            "UPDATE videos SET title = ?2 WHERE id = (SELECT video FROM downloads WHERE id = ?1)",
            params![download_id, new_title],
        )?;
        Ok(())
    }

    /// Renames a finished video's latest download on disk (single file preserving its extension, or dedicated /
    /// newly created subfolder for multi-file items) and updates `videos.title`, `downloads.file_path`, and
    /// `download_files.file_path`. Returns `(download_id, new_primary_path)`.
    pub fn rename_video(
        &self,
        video_row: i64,
        new_name: &str,
        protected_roots: &[PathBuf],
    ) -> Result<(i64, String), HistoryError> {
        let download_id: i64 = {
            let connection = self.database.lock();
            connection
                .query_row(
                    "SELECT id FROM downloads WHERE video = ?1 ORDER BY downloaded_at DESC, id DESC LIMIT 1",
                    [video_row],
                    |row| row.get(0),
                )
                .optional()?
                .ok_or(HistoryError::NotFound)?
        };
        let new_primary =
            self.rename_download_with_context(download_id, new_name, None, protected_roots)?;
        Ok((download_id, new_primary))
    }

    /// Renames a finished `download_id` on disk and in History (`known_destination` comes from `QueueItem::folder`
    /// when invoked from Downloads so loose posts inside a rule folder cleanly create a new `<new_name>` subfolder).
    pub fn rename_download(
        &self,
        download_id: i64,
        new_name: &str,
        known_destination: Option<&Path>,
    ) -> Result<String, HistoryError> {
        self.rename_download_with_context(download_id, new_name, known_destination, &[])
    }

    fn rename_download_with_context(
        &self,
        download_id: i64,
        new_name: &str,
        known_destination: Option<&Path>,
        protected_roots: &[PathBuf],
    ) -> Result<String, HistoryError> {
        let valid = crate::rename::validate_name(new_name)
            .map_err(|detail| HistoryError::InvalidName { detail })?;
        struct RenameTarget {
            video_row: i64,
            video_title: String,
            is_post: bool,
            primary_path: String,
            entries: Vec<(Option<u32>, PathBuf)>,
        }
        let target = {
            let connection = self.database.lock();
            let (video_row, video_title, is_post, primary_path): (i64, String, bool, String) =
                connection
                    .query_row(
                        "SELECT v.id, v.title, v.post_images IS NOT NULL, d.file_path
                         FROM downloads d JOIN videos v ON v.id = d.video WHERE d.id = ?1",
                        [download_id],
                        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                    )
                    .optional()?
                    .ok_or(HistoryError::NotFound)?;
            let mut stmt = connection.prepare(
                "SELECT position, file_path FROM download_files WHERE download = ?1 ORDER BY position",
            )?;
            let mut entries: Vec<(Option<u32>, PathBuf)> = stmt
                .query_map([download_id], |row| {
                    Ok((
                        Some(row.get::<_, u32>(0)?),
                        PathBuf::from(row.get::<_, String>(1)?),
                    ))
                })?
                .collect::<Result<_, _>>()?;
            if entries.is_empty() {
                entries.push((None, PathBuf::from(&primary_path)));
            }
            RenameTarget {
                video_row,
                video_title,
                is_post,
                primary_path,
                entries,
            }
        };
        let RenameTarget {
            video_row,
            video_title,
            is_post,
            primary_path,
            entries,
        } = target;

        let all_paths: Vec<PathBuf> = entries.iter().map(|(_, path)| path.clone()).collect();
        let existing_paths: Vec<PathBuf> = all_paths
            .iter()
            .filter(|path| path.exists())
            .cloned()
            .collect();
        if existing_paths.is_empty() {
            return Err(HistoryError::FileMissing { path: primary_path });
        }

        let updated_paths: Vec<PathBuf> = if all_paths.len() == 1 {
            let renamed = crate::rename::rename_single_file(&all_paths[0], &valid, false)
                .map_err(map_disk_rename_error)?;
            vec![renamed]
        } else {
            let common = relocate::common_folder(&existing_paths).ok_or_else(|| {
                HistoryError::RenameFailed {
                    path: primary_path.clone(),
                    detail: "files don't share a common folder".to_owned(),
                }
            })?;
            let in_place_dir = self.dedicated_subfolder_for(&SubfolderCheck {
                download_id,
                video_title: &video_title,
                is_post,
                common: &common,
                files: &existing_paths,
                known_destination,
                protected_roots,
            });
            match in_place_dir {
                Some(dir) => crate::rename::rename_folder_in_place(&dir, &valid, &all_paths, false)
                    .map_err(map_disk_rename_error)?,
                None => {
                    crate::rename::move_files_into_new_subfolder(&common, &valid, &all_paths, false)
                        .map_err(map_disk_rename_error)?
                }
            }
        };

        let new_primary = updated_paths
            .first()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| primary_path.clone());

        let mut connection = self.database.lock();
        let transaction = connection.transaction()?;
        for ((pos, _), new_path) in entries.iter().zip(&updated_paths) {
            if let Some(position) = pos {
                transaction.execute(
                    "UPDATE download_files SET file_path = ?3 WHERE download = ?1 AND position = ?2",
                    params![download_id, position, new_path.display().to_string()],
                )?;
            }
        }
        transaction.execute(
            "UPDATE downloads SET file_path = ?2 WHERE id = ?1",
            params![download_id, new_primary],
        )?;
        transaction.execute(
            "UPDATE videos SET title = ?2 WHERE id = ?1",
            params![video_row, valid],
        )?;
        transaction.commit()?;
        Ok(new_primary)
    }

    fn dedicated_subfolder_for(&self, check: &SubfolderCheck<'_>) -> Option<PathBuf> {
        let SubfolderCheck {
            download_id,
            video_title,
            is_post,
            common,
            files,
            known_destination,
            protected_roots,
        } = *check;
        let _parent = common.parent()?;
        if protected_roots
            .iter()
            .any(|root| crate::rename::same_path_ci(common, root))
        {
            return None;
        }
        if let Some(dest) = known_destination {
            if crate::rename::same_path_ci(common, dest) {
                return None;
            }
            if let Some(rel) = relocate::moved_within(common, dest, Path::new("")) {
                let first = rel.components().next()?;
                let top_sub = dest.join(first.as_os_str());
                if !self.other_history_files_inside(download_id, &top_sub)
                    && crate::rename::no_foreign_entries_in_dir(&top_sub, files)
                {
                    return Some(top_sub);
                }
                return None;
            }
        }
        if self.other_history_files_inside(download_id, common) {
            return None;
        }
        if !crate::rename::no_foreign_entries_in_dir(common, files) {
            return None;
        }
        if is_post
            && !common
                .file_name()
                .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(video_title))
        {
            return None;
        }
        Some(common.to_path_buf())
    }

    fn other_history_files_inside(&self, download_id: i64, dir: &Path) -> bool {
        let raw = dir.to_string_lossy();
        let slash = format!(
            "{}/%",
            escape_like(raw.trim_end_matches(['\\', '/'])).replace('\\', "/")
        );
        let backslash = format!(
            "{}\\\\%",
            escape_like(raw.trim_end_matches(['\\', '/'])).replace('/', "\\")
        );
        let connection = self.database.lock();
        connection
            .query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM downloads d
                    WHERE d.id != ?1
                      AND (lower(replace(d.file_path, '\\', '/')) LIKE lower(?2) ESCAPE '\\'
                        OR lower(d.file_path) LIKE lower(?3) ESCAPE '\\')
                    UNION ALL
                    SELECT 1 FROM download_files df
                    WHERE df.download != ?1
                      AND (lower(replace(df.file_path, '\\', '/')) LIKE lower(?2) ESCAPE '\\'
                        OR lower(df.file_path) LIKE lower(?3) ESCAPE '\\')
                )",
                params![download_id, slash, backslash],
                |row| row.get::<_, bool>(0),
            )
            .unwrap_or(true)
    }

    /// Removes a video and its downloads from the history and from `archive.txt`, so it can be downloaded again.
    /// Its files stay where they are.
    pub fn forget(&self, video_row: i64) -> Result<(), HistoryError> {
        match self.forget_all(&[video_row])? {
            0 => Err(HistoryError::NotFound),
            _ => Ok(()),
        }
    }

    /// Forgets several videos at once, as `forget` does each, with `archive.txt` rewritten once, and answers how many
    /// were in the history.
    pub fn forget_all(&self, video_rows: &[i64]) -> Result<u32, HistoryError> {
        let mut connection = self.database.lock();
        let transaction = connection.transaction()?;
        let mut removed = 0;
        let mut thumbnails = Vec::new();
        {
            let mut thumbnail = transaction.prepare(
                "SELECT thumbnail_file FROM videos WHERE id = ?1 AND thumbnail_file <> ''",
            )?;
            let mut delete = transaction.prepare("DELETE FROM videos WHERE id = ?1")?;
            for video_row in video_rows {
                if let Some(name) = thumbnail
                    .query_row([video_row], |row| row.get::<_, String>(0))
                    .optional()?
                {
                    thumbnails.push(name);
                }
                removed += delete.execute([video_row])?;
            }
        }
        transaction.commit()?;
        self.write_archive(&connection)?;
        // Its thumbnail goes with it; one left behind would only take room. So does its creator's picture, when no
        // other link, download or History item refers to them.
        if let Some(folder) = &self.thumbnails_folder {
            for name in thumbnails {
                let _ = std::fs::remove_file(folder.join(name));
            }
        }
        if let Some(pictures) = crate::creator_pictures::pictures() {
            pictures.prune_soon();
        }
        Ok(removed as u32)
    }

    /// The history with the folder its thumbnails are kept in, so Forget deletes them too.
    pub fn with_thumbnails_folder(self, folder: PathBuf) -> Self {
        Self {
            thumbnails_folder: Some(folder),
            ..self
        }
    }

    /// Every video without a thumbnail kept (none made yet, and not one that can't be), newest first, with what one
    /// can be made from: a post's first file, then its picture on the site; a video's or a song's picture on the site,
    /// then a frame or the cover of its own file; nothing for a file host's files.
    pub fn needing_thumbnails(&self) -> Result<Vec<ThumbnailJob>, HistoryError> {
        let connection = self.database.lock();
        let mut statement = connection.prepare(&format!(
            "SELECT v.id, v.site, v.video_id, v.thumbnail_url, v.post_images IS NOT NULL,
                v.file_count IS NOT NULL, d.file_path
            {VIDEOS_WITH_LATEST_DOWNLOAD}
            WHERE v.thumbnail_file IS NULL
            ORDER BY v.id DESC"
        ))?;
        let jobs = statement
            .query_map([], |row| {
                let site: String = row.get(1)?;
                let video_id: String = row.get(2)?;
                let link = row.get::<_, Option<String>>(3)?.map(ThumbnailSource::Link);
                let file = ThumbnailSource::File(PathBuf::from(row.get::<_, String>(6)?));
                let (is_post, is_share): (bool, bool) = (row.get(4)?, row.get(5)?);
                let sources = if is_share {
                    Vec::new()
                } else if is_post {
                    std::iter::once(file).chain(link).collect()
                } else {
                    link.into_iter().chain(std::iter::once(file)).collect()
                };
                Ok(ThumbnailJob {
                    video_row: row.get(0)?,
                    file_name: thumbnails::file_name(&site, &video_id),
                    sources,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(jobs)
    }

    /// Notes a video's kept thumbnail by its name, or "" when none can be made, so it isn't tried again.
    pub fn set_thumbnail(&self, video_row: i64, file_name: &str) -> Result<(), HistoryError> {
        self.database.lock().execute(
            "UPDATE videos SET thumbnail_file = ?2 WHERE id = ?1",
            params![video_row, file_name],
        )?;
        Ok(())
    }

    /// Every kept thumbnail's video and name.
    pub fn thumbnail_files(&self) -> Result<Vec<(i64, String)>, HistoryError> {
        let connection = self.database.lock();
        let mut statement = connection
            .prepare("SELECT id, thumbnail_file FROM videos WHERE thumbnail_file <> ''")?;
        let files = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        Ok(files)
    }

    /// Forgets that these videos' thumbnails were made, so they're made again: their files are gone.
    pub fn clear_thumbnails(&self, video_rows: &[i64]) -> Result<(), HistoryError> {
        let mut connection = self.database.lock();
        let transaction = connection.transaction()?;
        {
            let mut clear =
                transaction.prepare("UPDATE videos SET thumbnail_file = NULL WHERE id = ?1")?;
            for video_row in video_rows {
                clear.execute([video_row])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    /// Rewrites `archive.txt` from the database: one `<site> <id>` line per video, in the order they were first
    /// downloaded, as yt-dlp's `--download-archive` writes it.
    fn write_archive(&self, connection: &Connection) -> Result<(), HistoryError> {
        let mut statement = connection.prepare("SELECT site, video_id FROM videos ORDER BY id")?;
        let lines = statement
            .query_map([], |row| {
                Ok(format!(
                    "{} {}\n",
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?
                ))
            })?
            .collect::<Result<String, _>>()?;
        write_atomically(&self.archive_path, lines.as_bytes()).map_err(|error| {
            HistoryError::Archive {
                detail: error.to_string(),
            }
        })
    }

    /// Queries the history in batch for downloaded `(site, video_id)` pairs and candidate page/thumbnail URLs
    /// matching the given hosts (or every downloaded video when `full_url_scan` is set), and the files taken from
    /// `file_links`.
    pub fn match_urls(
        &self,
        site_ids: &[(String, String)],
        file_links: &[FileLink],
        bare_hosts: &[String],
        full_url_scan: bool,
    ) -> Result<HistoryUrlMatches, HistoryError> {
        let connection = self.database.lock();
        let mut matched_site_ids = HashSet::new();
        let mut by_site: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (site, video_id) in site_ids {
            if !site.is_empty() && !video_id.is_empty() {
                by_site
                    .entry(site.as_str())
                    .or_default()
                    .push(video_id.as_str());
            }
        }
        for (site, mut ids) in by_site {
            ids.sort_unstable();
            ids.dedup();
            for chunk in ids.chunks(400) {
                let placeholders: Vec<String> =
                    (0..chunk.len()).map(|i| format!("?{}", i + 2)).collect();
                let sql = format!(
                    "SELECT v.video_id FROM videos v
                    WHERE v.site = ?1 AND v.video_id IN ({})
                      AND EXISTS (SELECT 1 FROM downloads d WHERE d.video = v.id)",
                    placeholders.join(", ")
                );
                let mut params_vec: Vec<Value> = Vec::with_capacity(chunk.len() + 1);
                params_vec.push(Value::Text(site.to_owned()));
                for id in chunk {
                    params_vec.push(Value::Text((*id).to_owned()));
                }
                let mut statement = connection.prepare(&sql)?;
                let rows = statement
                    .query_map(params_from_iter(&params_vec), |row| row.get::<_, String>(0))?;
                for row in rows {
                    matched_site_ids.insert((site.to_owned(), row?));
                }
            }
        }

        let mut taken_files = Vec::new();
        for chunk in file_links.chunks(400) {
            let places = |count: usize| vec!["?"; count].join(", ");
            let addresses: Vec<&str> = chunk
                .iter()
                .filter_map(|link| link.address.as_deref())
                .collect();
            let mut statement = connection.prepare(&format!(
                "SELECT f.fingerprint, f.address, v.site, v.video_id FROM file_links f JOIN videos v ON v.id = f.video
                WHERE (f.fingerprint IN ({}) OR f.address IN ({}))
                    AND EXISTS (SELECT 1 FROM downloads d WHERE d.video = v.id)",
                places(chunk.len()),
                places(addresses.len())
            ))?;
            let values = chunk
                .iter()
                .map(|link| link.fingerprint.as_str())
                .chain(addresses);
            let rows = statement.query_map(params_from_iter(values), |row| {
                Ok(TakenFile {
                    link: FileLink {
                        fingerprint: row.get(0)?,
                        address: row.get(1)?,
                    },
                    site: row.get(2)?,
                    video_id: row.get(3)?,
                })
            })?;
            for row in rows {
                taken_files.push(row?);
            }
        }

        let mut urls = Vec::new();
        if full_url_scan {
            let mut statement = connection.prepare(concat!(
                "SELECT ",
                history_url_columns!(),
                " FROM videos v WHERE EXISTS (SELECT 1 FROM downloads d WHERE d.video = v.id)"
            ))?;
            let rows = statement.query_map([], HistoryUrl::from_row)?;
            for row in rows {
                urls.push(row?);
            }
        } else if !bare_hosts.is_empty() {
            let mut conditions = Vec::new();
            let mut values = Vec::new();
            for host in bare_hosts {
                if host.is_empty() {
                    continue;
                }
                values.push(Value::Text(format!("%{}%", escape_like(host))));
                let index = values.len();
                conditions.push(format!(
                    "(v.url LIKE ?{index} ESCAPE '\\' OR v.thumbnail_url LIKE ?{index} ESCAPE '\\')"
                ));
            }
            if !conditions.is_empty() {
                let sql = format!(
                    concat!(
                        "SELECT ",
                        history_url_columns!(),
                        " FROM videos v WHERE ({}) AND EXISTS (SELECT 1 FROM downloads d WHERE d.video = v.id)"
                    ),
                    conditions.join(" OR ")
                );
                let mut statement = connection.prepare(&sql)?;
                let rows = statement.query_map(params_from_iter(&values), HistoryUrl::from_row)?;
                for row in rows {
                    urls.push(row?);
                }
            }
        }

        Ok(HistoryUrlMatches {
            site_ids: matched_site_ids,
            taken_files,
            urls,
        })
    }
}

struct SubfolderCheck<'a> {
    download_id: i64,
    video_title: &'a str,
    is_post: bool,
    common: &'a Path,
    files: &'a [PathBuf],
    known_destination: Option<&'a Path>,
    protected_roots: &'a [PathBuf],
}

fn map_disk_rename_error(error: crate::rename::DiskRenameError) -> HistoryError {
    match error {
        crate::rename::DiskRenameError::Missing { path } => HistoryError::FileMissing { path },
        crate::rename::DiskRenameError::NameTaken { path } => HistoryError::NameTaken { path },
        crate::rename::DiskRenameError::Io { path, detail } => {
            HistoryError::RenameFailed { path, detail }
        }
    }
}

/// Populates `canonical_site` and `site_stem` for any pre-migration or backup-restored `videos` rows.
fn backfill_canonical_sites(connection: &mut rusqlite::Connection) -> Result<(), HistoryError> {
    let rows: Vec<(i64, String, String, String)> = {
        let mut statement = connection.prepare(
            "SELECT id, site, site_name, url FROM videos WHERE canonical_site = '' OR site_stem = ''",
        )?;
        statement
            .query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })?
            .collect::<Result<_, _>>()?
    };
    if rows.is_empty() {
        return Ok(());
    }
    let transaction = connection.transaction()?;
    {
        let mut update = transaction
            .prepare("UPDATE videos SET canonical_site = ?1, site_stem = ?2 WHERE id = ?3")?;
        for (id, site, site_name, url) in rows {
            let canonical = crate::sites::canonical_site(&site, &site_name, &url);
            update.execute(params![canonical.key, canonical.stem, id])?;
        }
    }
    transaction.commit()?;
    Ok(())
}

/// Whether a post's file is one of its images and videos, which is what its count holds: not a .zip or a .pdf beside
/// them. A file of a type Tsundoku doesn't know counts.
fn counts_in_post(path: &str) -> bool {
    let types = crate::file_types::defaults();
    matches!(
        crate::file_types::type_of_file(types, path),
        "images" | "videos" | "other"
    )
}

/// Matched History records returned by [`History::match_urls`].
#[derive(Debug, Default)]
pub struct HistoryUrlMatches {
    pub site_ids: HashSet<(String, String)>,
    pub taken_files: Vec<TakenFile>,
    pub urls: Vec<HistoryUrl>,
}

/// The link a downloaded file was taken from, with what the history knows the file by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakenFile {
    pub link: FileLink,
    pub site: String,
    pub video_id: String,
}

/// A downloaded video's or post's addresses, with what the history knows it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryUrl {
    pub url: String,
    pub thumbnail_url: Option<String>,
    pub site: String,
    pub video_id: String,
    /// Taken from the browser: `url` is the page it came from.
    pub from_browser: bool,
}

impl HistoryUrl {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            url: row.get(0)?,
            thumbnail_url: row.get(1)?,
            site: row.get(2)?,
            video_id: row.get(3)?,
            from_browser: row.get(4)?,
        })
    }
}

/// How much of a post its downloads took, all together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartlyTaken {
    pub taken: u32,
    /// Its images and videos when it was last read.
    pub total: u32,
}

fn video_from_row(row: &Row) -> rusqlite::Result<VideoInfo> {
    Ok(VideoInfo {
        site: row.get(1)?,
        site_name: row.get(2)?,
        video_id: row.get(3)?,
        url: row.get(4)?,
        title: row.get(5)?,
        uploader: row.get(6)?,
        account: None,
        duration_seconds: row.get(7)?,
        upload_date: row.get(8)?,
        thumbnail_url: row.get(9)?,
        best_height: row.get(10)?,
        post: match (row.get(12)?, row.get(13)?) {
            (Some(images), Some(videos)) => Some(PostContents {
                images,
                videos,
                others: 0,
            }),
            _ => None,
        },
        files: match (row.get(14)?, row.get::<_, Option<i64>>(15)?) {
            (Some(count), Some(bytes)) => Some(FileContents {
                count,
                bytes: bytes.max(0) as u64,
            }),
            _ => None,
        },
        post_files: Vec::new(),
        shared_files: Vec::new(),
        playlist: None,
        tags: Vec::new(),
        pixiv: None,
        fanbox: None,
        links: Vec::new(),
        trackers: Vec::new(),
        direct: None,
        checksum: None,
    })
}

/// The WHERE clause for a query's search and filters over `VIDEOS_WITH_LATEST_DOWNLOAD`, empty for none, and the
/// values its `?1`, `?2`… stand for.
fn filter_of(query: &HistoryQuery) -> (String, Vec<Value>) {
    let mut conditions = Vec::new();
    let mut values = Vec::new();
    for word in query
        .search
        .as_deref()
        .unwrap_or_default()
        .split_whitespace()
    {
        values.push(Value::Text(format!("%{}%", escape_like(word))));
        let index = values.len();
        conditions.push(format!(
            "(v.title LIKE ?{index} ESCAPE '\\' \
             OR v.uploader LIKE ?{index} ESCAPE '\\' \
             OR v.url LIKE ?{index} ESCAPE '\\' \
             OR v.site LIKE ?{index} ESCAPE '\\' \
             OR v.site_name LIKE ?{index} ESCAPE '\\' \
             OR v.canonical_site LIKE ?{index} ESCAPE '\\' \
             OR d.file_path LIKE ?{index} ESCAPE '\\' \
             OR EXISTS (SELECT 1 FROM download_files f JOIN downloads df ON df.id = f.download WHERE df.video = v.id AND f.file_path LIKE ?{index} ESCAPE '\\'))"
        ));
    }
    if let Some(origin) = query.origin {
        values.push(Value::Text(origin.as_str().to_owned()));
        conditions.push(format!(
            "EXISTS (SELECT 1 FROM downloads o WHERE o.video = v.id AND o.origin = ?{})",
            values.len()
        ));
    }
    if let Some(site) = &query.site {
        values.push(Value::Text(crate::sites::canonical_site_key(site)));
        conditions.push(format!("v.canonical_site = ?{}", values.len()));
    }
    if let Some(preset) = &query.preset {
        values.push(Value::Text(preset.clone()));
        conditions.push(format!(
            "EXISTS (SELECT 1 FROM downloads p WHERE p.video = v.id AND p.preset = ?{})",
            values.len()
        ));
    }
    if let Some(kind) = query.kind {
        values.push(Value::Text(kind.as_str().to_owned()));
        conditions.push(format!(
            "EXISTS (SELECT 1 FROM downloads k WHERE k.video = v.id AND k.kind = ?{})",
            values.len()
        ));
    }
    match query.files {
        Some(FileState::Missing) => {
            conditions.push("d.id IN (SELECT download FROM temp.missing_files)".to_owned());
        }
        Some(FileState::Present) => {
            conditions.push("d.id NOT IN (SELECT download FROM temp.missing_files)".to_owned());
        }
        None => {}
    }
    if let Some(from) = query.downloaded_from {
        values.push(Value::Integer(from));
        conditions.push(format!("d.downloaded_at >= ?{}", values.len()));
    }
    if let Some(until) = query.downloaded_until {
        values.push(Value::Integer(until));
        conditions.push(format!("d.downloaded_at < ?{}", values.len()));
    }
    if let Some(source) = query.watched_source {
        values.push(Value::Integer(source));
        conditions.push(format!(
            "EXISTS (SELECT 1 FROM watched_items w WHERE w.source = ?{} AND w.site = v.site AND w.item_id = v.video_id)",
            values.len()
        ));
    }
    if let Some(folder) = query
        .folder
        .as_deref()
        .map(normalize_folder_key)
        .filter(|folder| !folder.is_empty())
    {
        values.push(Value::Text(folder));
        let index = values.len();
        let download_folder = sql_folder_expr("af.file_path");
        let post_folder = sql_folder_expr("df.file_path");
        conditions.push(format!(
            "EXISTS (SELECT 1 FROM downloads af WHERE af.video = v.id \
             AND (lower({download_folder}) = ?{index} \
                  OR EXISTS (SELECT 1 FROM download_files df WHERE df.download = af.id AND lower({post_folder}) = ?{index})))"
        ));
    }
    let filter = if conditions.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", conditions.join(" AND "))
    };
    (filter, values)
}

/// The IDs of the files that aren't there anymore. The disk is asked about several at a time, since a slow or network
/// drive answers each slowly.
fn missing_files(files: &[(i64, String)]) -> Vec<i64> {
    let chunk = files.len().div_ceil(8).max(1);
    std::thread::scope(|scope| {
        let checks: Vec<_> = files
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .filter(|(_, path)| !Path::new(path).exists())
                        .map(|(id, _)| *id)
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        checks
            .into_iter()
            .flat_map(|check| check.join().unwrap_or_default())
            .collect()
    })
}

/// Checks file existence in parallel while off the database lock, keeping one boolean per path in input order.
fn files_present(paths: &[String]) -> Vec<bool> {
    if paths.is_empty() {
        return Vec::new();
    }
    let chunk = paths.len().div_ceil(8).max(1);
    std::thread::scope(|scope| {
        let checks: Vec<_> = paths
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .map(|path| Path::new(path).exists())
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        checks
            .into_iter()
            .flat_map(|check| check.join().unwrap_or_default())
            .collect()
    })
}

fn export_origin_and_kind(
    kind: &str,
    origin_raw: &str,
    details: &RuleDetails,
) -> (&'static str, &'static str) {
    let kind_label = match kind {
        "audio" => "Audio",
        "post" => "Post",
        "file" => "File",
        "torrent" => "Torrent",
        _ => "Video",
    };
    let origin = if kind == "torrent" || origin_raw == "torrent" {
        "Torrent"
    } else if origin_raw == "browser" || details.from_browser == Some(true) {
        "Browser"
    } else if kind == "file" {
        "File Host"
    } else if kind == "post" {
        "Post"
    } else {
        "Video Site"
    };
    (origin, kind_label)
}

fn dedup_export_urls(rows: &[HistoryExportRow]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut urls = Vec::new();
    for row in rows {
        if !row.url.is_empty() && seen.insert(row.url.clone()) {
            urls.push(row.url.clone());
        }
    }
    urls
}

/// Formats deduplicated URLs one per line for `.txt` export alongside the unique URL count.
pub fn format_export_txt(rows: &[HistoryExportRow]) -> (String, u32) {
    let urls = dedup_export_urls(rows);
    let count = u32::try_from(urls.len()).unwrap_or(u32::MAX);
    let content = if urls.is_empty() {
        String::new()
    } else {
        format!("{}\n", urls.join("\n"))
    };
    (content, count)
}

/// Appends one RFC 4180 CSV field, doubling internal quotes and quoting when needed.
fn push_csv_field(out: &mut String, field: &str) {
    if field.contains([',', '"', '\r', '\n']) {
        out.push('"');
        for ch in field.chars() {
            if ch == '"' {
                out.push('"');
            }
            out.push(ch);
        }
        out.push('"');
    } else {
        out.push_str(field);
    }
}

/// Formats History rows as UTF-8 BOM RFC 4180 CSV (`\r\n` line endings) compatible with Windows Excel.
pub fn format_export_csv(rows: &[HistoryExportRow]) -> (String, u32) {
    let mut out = String::from(
        "\u{FEFF}Title,Uploader,Site,Origin,Kind,Preset,URL,Downloaded At,File Size (Bytes),On Disk,File Path\r\n",
    );
    for row in rows {
        let site = if row.site_name.is_empty() {
            row.site.as_str()
        } else {
            row.site_name.as_str()
        };
        let downloaded_at = crate::local_time::format_utc_iso8601(row.downloaded_at);
        let file_size = row
            .file_size
            .map(|size| size.to_string())
            .unwrap_or_default();
        let on_disk = if row.on_disk { "Yes" } else { "No" };
        let fields = [
            row.title.as_str(),
            row.uploader.as_deref().unwrap_or(""),
            site,
            row.origin,
            row.kind,
            row.preset.as_str(),
            row.url.as_str(),
            downloaded_at.as_str(),
            file_size.as_str(),
            on_disk,
            row.file_path.as_str(),
        ];
        for (index, field) in fields.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            push_csv_field(&mut out, field);
        }
        out.push_str("\r\n");
    }
    let count = u32::try_from(rows.len()).unwrap_or(u32::MAX);
    (out, count)
}

fn sql_folder_expr(column: &str) -> String {
    format!(r"rtrim(rtrim({column}, replace(replace({column}, '\', ''), '/', '')), '\/')")
}

fn normalize_folder_key(folder: &str) -> String {
    folder.trim().trim_end_matches(['\\', '/']).to_lowercase()
}

fn folder_key_and_label(file_path: &str) -> Option<(String, String)> {
    let pos = file_path.rfind(['\\', '/'])?;
    let raw = file_path[..pos].trim_end_matches(['\\', '/']);
    if raw.is_empty() {
        return None;
    }
    let key = raw.to_lowercase();
    let label =
        if raw.len() == 2 && raw.as_bytes()[0].is_ascii_alphabetic() && raw.as_bytes()[1] == b':' {
            format!("{raw}\\")
        } else {
            raw.to_owned()
        };
    Some((key, label))
}

fn non_negative_size(value: Option<i64>) -> Option<u64> {
    value.filter(|&size| size >= 0).map(|size| size as u64)
}

fn max_recorded(current: Option<u64>, next: Option<u64>) -> Option<u64> {
    match (current, next) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    }
}

struct StorageBucketAccumulator {
    label: String,
    videos: HashSet<i64>,
    files: HashMap<String, Option<u64>>,
}

impl StorageBucketAccumulator {
    fn new(label: String) -> Self {
        Self {
            label,
            videos: HashSet::new(),
            files: HashMap::new(),
        }
    }

    fn record(&mut self, video_id: i64, file_key: &str, recorded: Option<u64>) {
        self.videos.insert(video_id);
        self.files
            .entry(file_key.to_owned())
            .and_modify(|existing| *existing = max_recorded(*existing, recorded))
            .or_insert(recorded);
    }

    fn into_entry(self, key: String, probed: &HashMap<String, Option<u64>>) -> HistoryStorageEntry {
        let mut on_disk_bytes = 0u64;
        let mut total_bytes = 0u64;
        let mut files = 0u32;
        let mut missing = 0u32;
        for (file_key, recorded) in self.files {
            match probed.get(&file_key).copied().flatten() {
                Some(length) => {
                    on_disk_bytes += length;
                    total_bytes += length;
                    files += 1;
                }
                None => {
                    total_bytes += recorded.unwrap_or(0);
                    missing += 1;
                }
            }
        }
        HistoryStorageEntry {
            key,
            label: self.label,
            on_disk_bytes,
            total_bytes,
            files,
            missing,
            items: u32::try_from(self.videos.len()).unwrap_or(u32::MAX),
        }
    }
}

fn sort_storage_entries(entries: &mut [HistoryStorageEntry]) {
    entries.sort_by(|left, right| {
        right
            .on_disk_bytes
            .cmp(&left.on_disk_bytes)
            .then_with(|| right.total_bytes.cmp(&left.total_bytes))
            .then_with(|| left.label.to_lowercase().cmp(&right.label.to_lowercase()))
            .then_with(|| left.key.cmp(&right.key))
    });
}

/// How many of a folder's files `probe_file_lengths` asks the disk about one by one. A folder holding more is listed once
/// instead, which gives every file's size in one answer, and one request rather than one a file on a network drive.
const ASKED_ONE_BY_ONE: usize = 4;

struct MatchingFileRow {
    video_id: i64,
    canonical_site: String,
    site_label: String,
    file_path: String,
    file_size: Option<i64>,
}

type FolderFiles = HashMap<String, (String, PathBuf)>;

/// Probes the on-disk size of each unique file path (keyed by lowercase path, ignoring letter case as Windows does).
/// Files are grouped by folder, and up to 8 folders are read concurrently.
fn probe_file_lengths(paths: &[String]) -> HashMap<String, Option<u64>> {
    // Each folder by its path in lowercase: the folder, and its files by lowercase name -> (lowercase full path, PathBuf).
    let mut by_folder: HashMap<String, (PathBuf, FolderFiles)> = HashMap::new();
    let mut resolved = HashMap::new();
    for raw in paths {
        let key = raw.to_lowercase();
        let path = PathBuf::from(raw);
        let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
            resolved.entry(key).or_insert(None);
            continue;
        };
        let (_, files) = by_folder
            .entry(folder.to_string_lossy().to_lowercase())
            .or_insert_with(|| (folder.to_path_buf(), HashMap::new()));
        files
            .entry(name.to_string_lossy().to_lowercase())
            .or_insert((key, path));
    }
    let folders: Vec<(PathBuf, FolderFiles)> = by_folder.into_values().collect();
    let next = AtomicUsize::new(0);
    let results: Vec<(String, Option<u64>)> = std::thread::scope(|scope| {
        let readers: Vec<_> = (0..folders.len().min(8))
            .map(|_| {
                scope.spawn(|| {
                    let mut out = Vec::new();
                    while let Some((folder, files)) =
                        folders.get(next.fetch_add(1, Ordering::Relaxed))
                    {
                        out.extend(folder_lengths(folder, files));
                    }
                    out
                })
            })
            .collect();
        readers
            .into_iter()
            .flat_map(|reader| reader.join().unwrap_or_default())
            .collect()
    });
    for (key, length) in results {
        resolved.insert(key, length);
    }
    resolved
}

/// Probes each path once and returns on-disk `HistorySize` (used by the throughput benchmark test).
#[cfg(test)]
fn size_on_disk(paths: &[String]) -> HistorySize {
    let mut unique_keys: HashSet<String> = HashSet::new();
    let mut unique_paths = Vec::new();
    for path in paths {
        if unique_keys.insert(path.to_lowercase()) {
            unique_paths.push(path.clone());
        }
    }
    let probed = probe_file_lengths(&unique_paths);
    let mut size = HistorySize::default();
    for length in probed.into_values() {
        match length {
            Some(bytes) => {
                size.bytes += bytes;
                size.total_bytes += bytes;
                size.files += 1;
            }
            None => size.missing += 1,
        }
    }
    size
}

/// On-disk byte lengths for one folder's requested files (`files` keyed by lowercase filename).
fn folder_lengths(folder: &Path, files: &FolderFiles) -> Vec<(String, Option<u64>)> {
    let listed = (files.len() > ASKED_ONE_BY_ONE)
        .then(|| std::fs::read_dir(folder).ok())
        .flatten();
    let Some(entries) = listed else {
        return files
            .values()
            .map(|(key, path)| (key.clone(), file_length(path)))
            .collect();
    };
    let mut left: HashMap<&str, (&str, &PathBuf)> = files
        .iter()
        .map(|(name, (key, path))| (name.as_str(), (key.as_str(), path)))
        .collect();
    let mut found = Vec::with_capacity(files.len());
    for entry in entries.flatten() {
        let Some((key, path)) =
            left.remove(entry.file_name().to_string_lossy().to_lowercase().as_str())
        else {
            continue;
        };
        let length = match entry.metadata() {
            Ok(metadata) if metadata.is_file() => Some(metadata.len()),
            _ => file_length(path),
        };
        found.push((key.to_owned(), length));
    }
    for (key, _) in left.into_values() {
        found.push((key.to_owned(), None));
    }
    found
}

/// A file's size, if it's there and is a file.
fn file_length(path: &Path) -> Option<u64> {
    std::fs::metadata(path)
        .ok()
        .filter(|metadata| metadata.is_file())
        .map(|metadata| metadata.len())
}

/// How many folders the files are in, each counted once, ignoring letter case as Windows does.
pub fn folder_count(files: &[PathBuf]) -> usize {
    let folders: std::collections::HashSet<String> = files
        .iter()
        .filter_map(|file| file.parent())
        .map(|folder| folder.to_string_lossy().to_lowercase())
        .collect();
    folders.len()
}

impl PastDownload {
    /// With `file_exists` checked on the disk: done once the database is free, since the disk can be slow.
    fn with_file_checked(self) -> Self {
        Self {
            file_exists: Path::new(&self.file_path).exists(),
            ..self
        }
    }
}

/// Strips query string and fragment so one-time tokens don't defeat `direct_video_id` or Downloaded Before checks.
fn alias_kind_name(kind: crate::mirrors::MirrorKind) -> &'static str {
    match kind {
        crate::mirrors::MirrorKind::Mirror => "mirror",
        crate::mirrors::MirrorKind::Aggregator => "aggregator",
        crate::mirrors::MirrorKind::ShortLink => "shortLink",
    }
}

fn alias_kind_from_name(name: &str) -> crate::mirrors::MirrorKind {
    match name {
        "aggregator" => crate::mirrors::MirrorKind::Aggregator,
        "shortLink" => crate::mirrors::MirrorKind::ShortLink,
        _ => crate::mirrors::MirrorKind::Mirror,
    }
}

fn load_aliases_for(
    connection: &Connection,
    videos: &[HistoryVideo],
) -> Result<HashMap<i64, Vec<HistoryAlias>>, HistoryError> {
    let primary_canons: HashMap<i64, String> = videos
        .iter()
        .map(|video| {
            (
                video.id,
                crate::mirrors::canonical_mirror_url(&video.video.url),
            )
        })
        .collect();
    let placeholders = std::iter::repeat_n("?", videos.len())
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "SELECT video, url, canonical_url, host_name, kind, site, video_id, checksum
        FROM download_aliases
        WHERE video IN ({placeholders})
        ORDER BY id"
    );
    let mut statement = connection.prepare(&sql)?;
    let params: Vec<Value> = videos
        .iter()
        .map(|video| Value::Integer(video.id))
        .collect();
    let mut by_video: HashMap<i64, Vec<HistoryAlias>> = HashMap::new();
    let rows = statement.query_map(params_from_iter(params), |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, Option<String>>(5)?,
            row.get::<_, Option<String>>(6)?,
            row.get::<_, Option<String>>(7)?,
        ))
    })?;
    for row in rows {
        let (video_id_key, url, canon, host_name, kind_raw, site, video_id, checksum) = row?;
        if primary_canons
            .get(&video_id_key)
            .is_some_and(|primary| primary == &canon)
        {
            continue;
        }
        by_video
            .entry(video_id_key)
            .or_default()
            .push(HistoryAlias {
                url,
                host_name,
                kind: alias_kind_from_name(&kind_raw),
                site,
                video_id,
                checksum,
            });
    }
    for aliases in by_video.values_mut() {
        aliases.sort_by_key(|alias| {
            let kind_group = match alias.kind {
                crate::mirrors::MirrorKind::Mirror => 0_u8,
                crate::mirrors::MirrorKind::Aggregator => 1_u8,
                crate::mirrors::MirrorKind::ShortLink => 2_u8,
            };
            (kind_group, crate::mirrors::host_rank(&alias.url))
        });
    }
    Ok(by_video)
}

pub(crate) fn canonical_url(url: &str) -> String {
    match reqwest::Url::parse(url) {
        Ok(mut parsed) => {
            parsed.set_query(None);
            parsed.set_fragment(None);
            parsed.to_string()
        }
        Err(_) => url.split(['?', '#']).next().unwrap_or("").to_owned(),
    }
}

/// Reads `DOWNLOAD_COLUMNS` starting at column `offset`. Its `file_exists` is false until `with_file_checked`.
fn download_from_row(row: &Row, offset: usize) -> rusqlite::Result<PastDownload> {
    Ok(PastDownload {
        id: row.get(offset)?,
        preset: row.get(offset + 1)?,
        file_exists: false,
        file_path: row.get(offset + 2)?,
        file_size: row.get(offset + 3)?,
        format: row.get(offset + 4)?,
        downloaded_at: row.get(offset + 5)?,
        // A download of one file has no rows in `download_files`.
        file_count: row.get::<_, u32>(offset + 6)?.max(1),
    })
}

/// A video in the history with its latest download, as the Rules editor's examples and Explain Rule Match see it.
pub struct ExampleDownload {
    /// What the history keeps of it: no handle (`account`), tags, trackers, page or playlist (`video_from_row`).
    pub video: VideoInfo,
    /// The preset's name when it was downloaded.
    pub preset: String,
    /// The file, or a post's first file.
    pub file_path: String,
    /// What its rules matched on besides (`downloads.rule_details`).
    pub rule_details: RuleDetails,
}

impl History {
    /// Looks up a single video's latest download with its saved `RuleDetails` for Explain Rule Match.
    pub fn example_download(&self, video_id: i64) -> Result<Option<ExampleDownload>, HistoryError> {
        let connection = self.database.lock();
        let mut statement = connection.prepare(&format!(
            "SELECT {VIDEO_COLUMNS}, d.preset, d.file_path, d.rule_details {VIDEOS_WITH_LATEST_DOWNLOAD}
            WHERE v.id = ?1 ORDER BY d.downloaded_at DESC, d.id DESC LIMIT 1"
        ))?;
        let mut rows = statement.query_map([video_id], |row| {
            Ok(ExampleDownload {
                video: video_from_row(row)?,
                preset: row.get(DOWNLOAD_OFFSET)?,
                file_path: row.get(DOWNLOAD_OFFSET + 1)?,
                rule_details: RuleDetails::from_column(row.get(DOWNLOAD_OFFSET + 2)?),
            })
        })?;
        rows.next().transpose().map_err(HistoryError::from)
    }
}

/// The `limit` videos most recently downloaded, newest first, each with its latest download.
pub(crate) fn newest_downloads(
    database: &Database,
    limit: u32,
) -> Result<Vec<ExampleDownload>, HistoryError> {
    let connection = database.lock();
    let mut statement = connection.prepare(&format!(
        "SELECT {VIDEO_COLUMNS}, d.preset, d.file_path, d.rule_details {VIDEOS_WITH_LATEST_DOWNLOAD}
        ORDER BY d.downloaded_at DESC, v.id DESC LIMIT ?1"
    ))?;
    let downloads = statement
        .query_map([limit], |row| {
            Ok(ExampleDownload {
                video: video_from_row(row)?,
                preset: row.get(DOWNLOAD_OFFSET)?,
                file_path: row.get(DOWNLOAD_OFFSET + 1)?,
                rule_details: RuleDetails::from_column(row.get(DOWNLOAD_OFFSET + 2)?),
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(downloads)
}

/// Makes `%`, `_` and `\` match themselves in a LIKE pattern that uses `ESCAPE '\'`.
fn escape_like(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn has_any_downloads(connection: &Connection) -> Result<bool, HistoryError> {
    Ok(connection
        .prepare_cached("SELECT EXISTS(SELECT 1 FROM downloads)")?
        .query_row([], |row| row.get::<_, bool>(0))?)
}

fn has_any_aliases(connection: &Connection) -> Result<bool, HistoryError> {
    Ok(connection
        .prepare_cached("SELECT EXISTS(SELECT 1 FROM download_aliases)")?
        .query_row([], |row| row.get::<_, bool>(0))?)
}

fn last_download_in_videos(
    connection: &Connection,
    site: &str,
    video_id: &str,
) -> Result<Option<PastDownload>, HistoryError> {
    Ok(connection
        .prepare_cached(concat!(
            "SELECT ",
            download_columns!(),
            " FROM downloads d JOIN videos v ON v.id = d.video \
            WHERE v.site = ?1 AND v.video_id = ?2 \
            ORDER BY d.downloaded_at DESC, d.id DESC LIMIT 1"
        ))?
        .query_row(params![site, video_id], |row| download_from_row(row, 0))
        .optional()?)
}

fn last_download_in_aliases_by_site_id(
    connection: &Connection,
    site: &str,
    video_id: &str,
) -> Result<Option<PastDownload>, HistoryError> {
    Ok(connection
        .prepare_cached(concat!(
            "SELECT ",
            download_columns!(),
            " FROM downloads d JOIN download_aliases a ON a.video = d.video \
            WHERE a.site = ?1 AND a.video_id = ?2 \
            ORDER BY d.downloaded_at DESC, d.id DESC LIMIT 1"
        ))?
        .query_row(params![site, video_id], |row| download_from_row(row, 0))
        .optional()?)
}

fn last_download_for_video_with(
    connection: &Connection,
    has_aliases: bool,
    video: &VideoInfo,
    mirrors: &[crate::mirrors::MirrorEntry],
) -> Result<Option<PastDownload>, HistoryError> {
    if let Some(hit) = last_download_in_videos(connection, &video.site, &video.video_id)? {
        return Ok(Some(hit));
    }

    let is_browser_direct = video.direct.as_ref().is_some_and(|d| d.from_browser);
    let mut site_ids: Vec<(&str, &str)> = vec![(&video.site, &video.video_id)];
    let mut canon_urls: Vec<String> = if is_browser_direct {
        Vec::new()
    } else {
        let canon = crate::mirrors::canonical_mirror_url(&video.url);
        if canon.is_empty() {
            Vec::new()
        } else {
            vec![canon]
        }
    };
    let mut checksums: Vec<String> = Vec::new();
    if let Some(hash) = video
        .checksum
        .as_deref()
        .map(|h| h.trim().to_ascii_lowercase())
        .filter(|h| !h.is_empty())
    {
        checksums.push(hash);
    }
    for mirror in mirrors {
        if let (Some(site), Some(video_id)) = (mirror.site.as_deref(), mirror.video_id.as_deref()) {
            let pair = (site, video_id);
            if !site_ids.contains(&pair) {
                site_ids.push(pair);
            }
        }
        let canon = crate::mirrors::canonical_mirror_url(&mirror.url);
        if !canon.is_empty() && !canon_urls.contains(&canon) {
            canon_urls.push(canon);
        }
        if let Some(hash) = mirror
            .checksum
            .as_deref()
            .map(|h| h.trim().to_ascii_lowercase())
            .filter(|h| !h.is_empty())
            && !checksums.contains(&hash)
        {
            checksums.push(hash);
        }
    }

    let incoming_size = crate::mirrors::known_total_bytes(video);

    // 2. Match saved (site, video_id) via separate indexed queries instead of LEFT JOIN ... OR.
    for (idx, &(site, video_id)) in site_ids.iter().enumerate() {
        let from_videos = if idx == 0 {
            None
        } else {
            last_download_in_videos(connection, site, video_id)?
        };
        let from_aliases = if has_aliases {
            last_download_in_aliases_by_site_id(connection, site, video_id)?
        } else {
            None
        };
        match (from_videos, from_aliases) {
            (Some(video_hit), Some(alias_hit)) => {
                let winner = if (video_hit.downloaded_at, video_hit.id)
                    >= (alias_hit.downloaded_at, alias_hit.id)
                {
                    video_hit
                } else {
                    alias_hit
                };
                return Ok(Some(winner));
            }
            (Some(video_hit), None) => return Ok(Some(video_hit)),
            (None, Some(alias_hit)) => return Ok(Some(alias_hit)),
            (None, None) => {}
        }
    }

    // 3. Match canonical URL across download_aliases and raw URL across videos.
    if has_aliases {
        for canon in &canon_urls {
            let hit: Option<PastDownload> = connection
                .prepare_cached(concat!(
                    "SELECT ",
                    download_columns!(),
                    " FROM downloads d \
                    JOIN videos v ON v.id = d.video \
                    JOIN download_aliases a ON a.video = v.id \
                    WHERE a.canonical_url = ?1 \
                    ORDER BY d.downloaded_at DESC, d.id DESC LIMIT 1"
                ))?
                .query_row([canon], |row| download_from_row(row, 0))
                .optional()?;
            if let Some(download) = hit {
                return Ok(Some(download));
            }
        }
    }
    let raw_urls: Vec<String> = (!is_browser_direct)
        .then(|| video.url.clone())
        .into_iter()
        .chain(mirrors.iter().map(|m| m.url.clone()))
        .collect();
    for url in &raw_urls {
        let hit: Option<PastDownload> = connection
            .prepare_cached(concat!(
                "SELECT ",
                download_columns!(),
                " FROM downloads d \
                JOIN videos v ON v.id = d.video \
                WHERE v.url = ?1 \
                ORDER BY d.downloaded_at DESC, d.id DESC LIMIT 1"
            ))?
            .query_row([url], |row| download_from_row(row, 0))
            .optional()?;
        if let Some(download) = hit {
            return Ok(Some(download));
        }
    }

    // 4. Match checksum in download_aliases (hard veto when known non-zero sizes disagree).
    if has_aliases {
        for hash in &checksums {
            let hit: Option<PastDownload> = connection
                .prepare_cached(concat!(
                    "SELECT ",
                    download_columns!(),
                    ", v.file_bytes FROM downloads d \
                    JOIN videos v ON v.id = d.video \
                    JOIN download_aliases a ON a.video = v.id \
                    WHERE a.checksum = ?1 \
                    ORDER BY d.downloaded_at DESC, d.id DESC LIMIT 1"
                ))?
                .query_row([hash], |row| {
                    let download = download_from_row(row, 0)?;
                    let known_bytes: Option<i64> = row.get(DOWNLOAD_WIDTH)?;
                    Ok((download, known_bytes))
                })
                .optional()?
                .and_then(|(download, known_bytes)| {
                    let stored_size = known_bytes
                        .or(download.file_size)
                        .and_then(|bytes| (bytes > 0).then_some(bytes as u64));
                    if let (Some(expected), Some(actual)) = (incoming_size, stored_size)
                        && expected != actual
                    {
                        return None;
                    }
                    Some(download)
                });
            if let Some(download) = hit {
                return Ok(Some(download));
            }
        }
    }

    // 5. Cross-host exact non-generic filename + exact non-zero byte size (single file or shared folder).
    match crate::mirrors::file_identity(video) {
        Some(crate::mirrors::FileIdentity::Single {
            normalized_name: Some(safe),
            size,
            ..
        }) if size > 0 => {
            let incoming_host = crate::mirrors::normalized_host(&video.url);
            let escaped_safe = escape_like(&safe);
            let slash_suffix = format!("%/{escaped_safe}");
            let backslash_suffix = format!(r"%\{escaped_safe}");
            let mut statement = connection.prepare_cached(concat!(
                "SELECT ",
                download_columns!(),
                ", v.url, v.site, v.title, v.file_bytes \
                FROM downloads d JOIN videos v ON v.id = d.video \
                WHERE (LOWER(v.title) = ?1 \
                    OR d.file_path LIKE ?2 ESCAPE '\\' \
                    OR d.file_path LIKE ?3 ESCAPE '\\') \
                  AND (v.file_bytes = ?4 OR d.file_size = ?4) \
                ORDER BY d.downloaded_at DESC, d.id DESC"
            ))?;
            let mut rows =
                statement.query(params![safe, slash_suffix, backslash_suffix, size as i64])?;
            while let Some(row) = rows.next()? {
                let download = download_from_row(row, 0)?;
                let row_url: String = row.get(DOWNLOAD_WIDTH)?;
                let row_site: String = row.get(DOWNLOAD_WIDTH + 1)?;
                let row_title: String = row.get(DOWNLOAD_WIDTH + 2)?;
                let row_bytes: Option<i64> = row.get(DOWNLOAD_WIDTH + 3)?;
                if row_site == video.site
                    || crate::mirrors::normalized_host(&row_url) == incoming_host
                {
                    continue;
                }
                let same_size = row_bytes
                    .or(download.file_size)
                    .is_some_and(|actual| actual > 0 && actual as u64 == size);
                if !same_size {
                    continue;
                }
                let same_name = crate::mirrors::normalized_filename(&row_title)
                    .is_some_and(|name| name == safe)
                    || Path::new(&download.file_path)
                        .file_name()
                        .and_then(|name| {
                            crate::mirrors::normalized_filename(&name.to_string_lossy())
                        })
                        .is_some_and(|name| name == safe);
                if same_name {
                    return Ok(Some(download));
                }
            }
        }
        Some(crate::mirrors::FileIdentity::Folder { total_bytes, files })
            if total_bytes > 0 && !files.is_empty() =>
        {
            let incoming_host = crate::mirrors::normalized_host(&video.url);
            let count = files.len() as i64;
            let mut statement = connection.prepare_cached(concat!(
                "SELECT ",
                download_columns!(),
                ", v.url, v.site, v.title, d.share_paths \
                FROM downloads d JOIN videos v ON v.id = d.video \
                WHERE v.file_count = ?1 AND v.file_bytes = ?2 \
                ORDER BY d.downloaded_at DESC, d.id DESC"
            ))?;
            let mut rows = statement.query(params![count, total_bytes as i64])?;
            while let Some(row) = rows.next()? {
                let download = download_from_row(row, 0)?;
                let row_url: String = row.get(DOWNLOAD_WIDTH)?;
                let row_site: String = row.get(DOWNLOAD_WIDTH + 1)?;
                let row_title: String = row.get(DOWNLOAD_WIDTH + 2)?;
                let share_paths_json: Option<String> = row.get(DOWNLOAD_WIDTH + 3)?;
                if row_site == video.site
                    || crate::mirrors::normalized_host(&row_url) == incoming_host
                {
                    continue;
                }
                let mut stored_files: Vec<(String, u64)> = {
                    let mut file_stmt = connection.prepare_cached(
                        "SELECT file_path, file_size FROM download_files WHERE download = ?1 ORDER BY position",
                    )?;
                    let file_rows = file_stmt
                        .query_map([download.id], |file_row| {
                            Ok((
                                file_row.get::<_, String>(0)?,
                                file_row.get::<_, Option<i64>>(1)?,
                            ))
                        })?
                        .collect::<Result<Vec<_>, _>>()?;
                    let share_paths: Vec<String> = share_paths_json
                        .and_then(|json| serde_json::from_str(&json).ok())
                        .unwrap_or_default();
                    let root_prefix = format!(
                        "{}/",
                        crate::hosts::safe_name(&row_title).to_ascii_lowercase()
                    );
                    if share_paths.len() == file_rows.len() && !share_paths.is_empty() {
                        share_paths
                            .into_iter()
                            .zip(file_rows)
                            .map(|(path, (_, size))| {
                                let norm = path.replace('\\', "/").to_ascii_lowercase();
                                let stripped = norm
                                    .strip_prefix(&root_prefix)
                                    .unwrap_or(&norm)
                                    .trim_start_matches('/')
                                    .to_owned();
                                (stripped, size.unwrap_or(0).max(0) as u64)
                            })
                            .collect()
                    } else {
                        file_rows
                            .into_iter()
                            .map(|(path, size)| {
                                let name = Path::new(&path)
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_ascii_lowercase())
                                    .unwrap_or_default();
                                (name, size.unwrap_or(0).max(0) as u64)
                            })
                            .collect()
                    }
                };
                stored_files.sort();
                if stored_files == files {
                    return Ok(Some(download));
                }
                let mut incoming_basenames: Vec<(String, u64)> = files
                    .iter()
                    .map(|(path, size)| {
                        let name = Path::new(path)
                            .file_name()
                            .map(|n| n.to_string_lossy().to_ascii_lowercase())
                            .unwrap_or_else(|| path.clone());
                        (name, *size)
                    })
                    .collect();
                incoming_basenames.sort();
                if stored_files == incoming_basenames {
                    return Ok(Some(download));
                }
            }
        }
        _ => {}
    }

    Ok(None)
}

fn find_browser_duplicate_with(
    connection: &Connection,
    has_aliases: bool,
    page_or_url: &str,
    file_name: &str,
    size: Option<u64>,
) -> Result<Option<PastDownload>, HistoryError> {
    let safe = crate::hosts::safe_name(file_name);
    if safe.is_empty() || page_or_url.trim().is_empty() {
        return Ok(None);
    }
    let canon = canonical_url(page_or_url);
    let mirror_canon = crate::mirrors::canonical_mirror_url(page_or_url);
    let incoming_host = crate::mirrors::normalized_host(page_or_url);
    let non_generic = !crate::mirrors::is_generic_filename(&safe);
    let escaped_safe = escape_like(&safe);
    let slash_suffix = format!("%/{escaped_safe}");
    let backslash_suffix = format!(r"%\{escaped_safe}");
    if has_aliases && !mirror_canon.is_empty() {
        let alias_hit: Option<(PastDownload, Option<i64>)> = connection
            .prepare_cached(concat!(
                "SELECT ",
                download_columns!(),
                ", v.file_bytes FROM downloads d \
                 JOIN videos v ON v.id = d.video \
                 JOIN download_aliases a ON a.video = v.id \
                 WHERE a.canonical_url = ?1 AND a.kind = 'mirror' \
                 ORDER BY d.downloaded_at DESC, d.id DESC LIMIT 1"
            ))?
            .query_row([&mirror_canon], |row| {
                let download = download_from_row(row, 0)?;
                let known_bytes: Option<i64> = row.get(DOWNLOAD_WIDTH)?;
                Ok((download, known_bytes))
            })
            .optional()?;
        if let Some((download, known_bytes)) = alias_hit {
            let stored_size = known_bytes
                .or(download.file_size)
                .and_then(|bytes| (bytes > 0).then_some(bytes as u64));
            let size_ok = match (size, stored_size) {
                (Some(expected), Some(actual)) if expected > 0 => expected == actual,
                _ => true,
            };
            if size_ok {
                return Ok(Some(download));
            }
        }
    }
    let mut statement = connection.prepare_cached(concat!(
        "SELECT ",
        download_columns!(),
        ", v.url, v.title, v.id FROM downloads d JOIN videos v ON v.id = d.video \
         WHERE LOWER(v.title) = LOWER(?1) \
            OR d.file_path LIKE ?2 ESCAPE '\\' \
            OR d.file_path LIKE ?3 ESCAPE '\\' \
         ORDER BY d.downloaded_at DESC, d.id DESC"
    ))?;
    let mut rows = statement.query(params![safe, slash_suffix, backslash_suffix])?;
    let mut cross_host_match: Option<PastDownload> = None;
    while let Some(row) = rows.next()? {
        let download = download_from_row(row, 0)?;
        let url: String = row.get(DOWNLOAD_WIDTH)?;
        let title: String = row.get(DOWNLOAD_WIDTH + 1)?;
        let video_row_id: i64 = row.get(DOWNLOAD_WIDTH + 2)?;
        let same_name = title.eq_ignore_ascii_case(&safe)
            || Path::new(&download.file_path)
                .file_name()
                .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(&safe));
        if !same_name {
            continue;
        }
        let same_page = canonical_url(&url) == canon
            || (has_aliases
                && !mirror_canon.is_empty()
                && connection
                    .prepare_cached(
                        "SELECT EXISTS (SELECT 1 FROM download_aliases WHERE video = ?1 AND canonical_url = ?2)",
                    )?
                    .query_row(params![video_row_id, mirror_canon], |alias_row| {
                        alias_row.get::<_, bool>(0)
                    })
                    .unwrap_or(false));
        if same_page {
            let same_size = match (size, download.file_size) {
                (Some(expected), Some(actual)) if actual >= 0 => actual as u64 == expected,
                _ => true,
            };
            if same_size {
                return Ok(Some(download));
            }
            continue;
        }
        if cross_host_match.is_none()
            && non_generic
            && let (Some(expected), Some(actual)) = (size, download.file_size)
            && expected > 0
            && actual > 0
            && actual as u64 == expected
            && crate::mirrors::normalized_host(&url) != incoming_host
        {
            cross_host_match = Some(download);
        }
    }
    Ok(cross_host_match)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    impl History {
        /// Every video matching the query, as one page.
        fn search(&self, query: &HistoryQuery) -> Result<Vec<HistoryVideo>, HistoryError> {
            Ok(self.page(query, 0, u32::MAX)?.videos)
        }
    }

    struct TestHistory {
        history: History,
        folder: tempfile::TempDir,
    }

    impl TestHistory {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let database = Arc::new(Database::open_in_memory().unwrap());
            let history = History::new(database, folder.path().join("archive.txt")).unwrap();
            Self { history, folder }
        }

        fn archive(&self) -> String {
            fs::read_to_string(self.folder.path().join("archive.txt")).unwrap()
        }
    }

    fn video(site: &str, video_id: &str, title: &str, uploader: &str, duration: f64) -> VideoInfo {
        VideoInfo {
            site: site.to_owned(),
            site_name: format!("{site}.com"),
            video_id: video_id.to_owned(),
            url: format!("https://{site}.com/{video_id}"),
            title: title.to_owned(),
            uploader: Some(uploader.to_owned()),
            account: None,
            duration_seconds: Some(duration),
            upload_date: Some("2005-04-24".to_owned()),
            thumbnail_url: None,
            best_height: Some(1080),
            post: None,
            files: None,
            post_files: Vec::new(),
            shared_files: Vec::new(),
            playlist: None,
            tags: Vec::new(),
            pixiv: None,
            fanbox: None,
            links: Vec::new(),
            trackers: Vec::new(),
            direct: None,
            checksum: None,
        }
    }

    fn download(preset: &str, downloaded_at: i64, file_size: i64) -> NewDownload {
        NewDownload {
            preset: preset.to_owned(),
            file_path: format!(r"C:\does\not\exist\{preset}-{downloaded_at}.mkv"),
            file_size: Some(file_size),
            format: Some("1080p · avc1 + mp4a".to_owned()),
            files: Vec::new(),
            downloaded_at,
            origin: HistoryOrigin::Tsundoku,
            kind: DownloadKind::Video,
            share_paths: Vec::new(),
            rule_details: Default::default(),
        }
    }

    fn titles(videos: &[HistoryVideo]) -> Vec<&str> {
        videos
            .iter()
            .map(|video| video.video.title.as_str())
            .collect()
    }

    #[test]
    fn writes_an_empty_archive_for_an_empty_history() {
        assert_eq!(TestHistory::new().archive(), "");
    }

    #[test]
    fn keeps_the_history_across_opens() {
        let folder = tempfile::tempdir().unwrap();
        let database = folder.path().join("tsundoku.db");
        let archive = folder.path().join("archive.txt");
        History::new(
            Arc::new(Database::open(&database).unwrap()),
            archive.clone(),
        )
        .unwrap()
        .record(
            &video("youtube", "jNQXAC9IVRw", "Me at the zoo", "jawed", 19.0),
            &download("Best Video", 1, 10),
        )
        .unwrap();

        fs::remove_file(&archive).unwrap();
        let reopened = History::new(
            Arc::new(Database::open(&database).unwrap()),
            archive.clone(),
        )
        .unwrap();
        assert!(
            reopened
                .last_download("youtube", "jNQXAC9IVRw")
                .unwrap()
                .is_some()
        );
        assert_eq!(
            fs::read_to_string(&archive).unwrap(),
            "youtube jNQXAC9IVRw\n",
            "rewritten on open"
        );
    }

    #[test]
    fn finds_the_latest_download_by_site_and_id() {
        let test = TestHistory::new();
        let zoo = video("youtube", "jNQXAC9IVRw", "Me at the zoo", "jawed", 19.0);
        test.history
            .record(&zoo, &download("Best Video", 100, 10))
            .unwrap();
        test.history
            .record(&zoo, &download("Best Audio", 200, 5))
            .unwrap();

        let last = test
            .history
            .last_download("youtube", "jNQXAC9IVRw")
            .unwrap()
            .unwrap();
        assert_eq!(
            (last.preset.as_str(), last.downloaded_at),
            ("Best Audio", 200)
        );
        assert!(!last.file_exists);
        assert_eq!(
            test.history.last_download("youtube", "other").unwrap(),
            None
        );
        assert_eq!(
            test.history.last_download("vimeo", "jNQXAC9IVRw").unwrap(),
            None,
            "the site matters"
        );
    }

    #[test]
    fn keeps_one_video_per_site_and_id_with_each_download() {
        let test = TestHistory::new();
        test.history
            .record(
                &video("youtube", "a", "Old Title", "x", 1.0),
                &download("Best Video", 100, 10),
            )
            .unwrap();
        test.history
            .record(
                &video("youtube", "a", "New Title", "x", 1.0),
                &download("Best Audio", 200, 5),
            )
            .unwrap();

        let videos = test.history.search(&HistoryQuery::default()).unwrap();
        assert_eq!(videos.len(), 1);
        assert_eq!(videos[0].video.title, "New Title", "details are refreshed");
        assert_eq!(
            videos[0].first_downloaded_at, 100,
            "the first download date is kept"
        );
        assert_eq!(videos[0].download_count, 2);
        assert_eq!(videos[0].last_download.preset, "Best Audio");
        let presets: Vec<_> = test
            .history
            .downloads_of(videos[0].id)
            .unwrap()
            .into_iter()
            .map(|d| d.preset)
            .collect();
        assert_eq!(presets, ["Best Audio", "Best Video"]);
    }

    #[test]
    fn writes_the_archive_in_yt_dlps_format() {
        let test = TestHistory::new();
        test.history
            .record(
                &video("youtube", "jNQXAC9IVRw", "a", "x", 1.0),
                &download("p", 1, 1),
            )
            .unwrap();
        test.history
            .record(
                &video("soundcloud", "62986583", "b", "x", 1.0),
                &download("p", 2, 1),
            )
            .unwrap();
        test.history
            .record(
                &video("youtube", "jNQXAC9IVRw", "a", "x", 1.0),
                &download("q", 3, 1),
            )
            .unwrap();
        assert_eq!(test.archive(), "youtube jNQXAC9IVRw\nsoundcloud 62986583\n");
    }

    #[test]
    fn forgetting_removes_the_video_and_its_archive_line() {
        let test = TestHistory::new();
        test.history
            .record(&video("youtube", "a", "A", "x", 1.0), &download("p", 1, 1))
            .unwrap();
        test.history
            .record(&video("youtube", "b", "B", "x", 1.0), &download("p", 2, 1))
            .unwrap();
        let a = test
            .history
            .search(&HistoryQuery::default())
            .unwrap()
            .into_iter()
            .find(|v| v.video.video_id == "a");

        test.history.forget(a.unwrap().id).unwrap();

        assert_eq!(test.archive(), "youtube b\n");
        assert_eq!(test.history.last_download("youtube", "a").unwrap(), None);
        let downloads: i64 = test
            .history
            .database
            .lock()
            .query_row("SELECT COUNT(*) FROM downloads", [], |row| row.get(0))
            .unwrap();
        assert_eq!(downloads, 1, "its downloads went with it");
        assert_eq!(test.history.forget(12345), Err(HistoryError::NotFound));
    }

    #[test]
    fn searches_titles_and_uploaders_word_by_word() {
        let test = TestHistory::new();
        test.history
            .record(
                &video("youtube", "1", "Me at the zoo", "jawed", 19.0),
                &download("p", 1, 1),
            )
            .unwrap();
        test.history
            .record(
                &video("youtube", "2", "100% Cats", "Felix", 60.0),
                &download("p", 2, 1),
            )
            .unwrap();
        test.history
            .record(
                &video("youtube", "3", "Zoo Tour", "someone", 30.0),
                &download("p", 3, 1),
            )
            .unwrap();
        let search = |text: &str| {
            let query = HistoryQuery {
                search: Some(text.to_owned()),
                ..HistoryQuery::default()
            };
            titles(&test.history.search(&query).unwrap())
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };

        assert_eq!(
            search("ZOO"),
            ["Me at the zoo", "Zoo Tour"],
            "ignoring case, oldest download first"
        );
        assert_eq!(search("zoo jawed"), ["Me at the zoo"]);
        assert_eq!(search("felix"), ["100% Cats"]);
        assert_eq!(search("100%"), ["100% Cats"], "% is matched literally");
        assert_eq!(search("_"), Vec::<String>::new(), "_ is matched literally");
        assert_eq!(search("   ").len(), 3);
    }

    #[test]
    fn searches_across_urls_sites_and_file_paths() {
        let test = TestHistory::new();
        let mut yt = video("youtube", "dQw4w9WgXcQ", "First Clip", "Alpha", 42.0);
        yt.url = "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_owned();
        test.history
            .record(
                &yt,
                &NewDownload {
                    file_path: r"D:\Media\Clips\funny-cat_100%.mkv".to_owned(),
                    ..download("best", 10, 100)
                },
            )
            .unwrap();

        let mut ig = video("instagram", "DfPQchkG1tg", "Spring Photos", "Bravo", 0.0);
        ig.url = "https://www.instagram.com/p/DfPQchkG1tg/".to_owned();
        ig.site_name = "instagram.com".to_owned();
        ig.post = Some(PostContents {
            images: 2,
            videos: 0,
            others: 0,
        });
        test.history
            .record(
                &ig,
                &NewDownload {
                    preset: String::new(),
                    file_path: r"D:\Pictures\Instagram\cover.jpg".to_owned(),
                    files: vec![
                        SavedFile {
                            path: r"D:\Pictures\Instagram\cover.jpg".to_owned(),
                            size: Some(50),
                        },
                        SavedFile {
                            path: r"D:\Pictures\Instagram\bonus_album\shot_02.png".to_owned(),
                            size: Some(60),
                        },
                    ],
                    file_size: Some(110),
                    format: None,
                    downloaded_at: 20,
                    origin: HistoryOrigin::Tsundoku,
                    kind: DownloadKind::Post,
                    share_paths: Vec::new(),
                    rule_details: Default::default(),
                },
            )
            .unwrap();

        let mut px = video("pixiv", "99887766", "Landscape Sketch", "Charlie", 0.0);
        px.url = "https://www.pixiv.net/artworks/99887766".to_owned();
        px.site_name = "pixiv.net".to_owned();
        test.history
            .record(
                &px,
                &NewDownload {
                    file_path: r"D:\Art\Pixiv\archive\99887766.zip".to_owned(),
                    ..download("", 30, 200)
                },
            )
            .unwrap();

        let search = |text: &str| {
            let query = HistoryQuery {
                search: Some(text.to_owned()),
                ..HistoryQuery::default()
            };
            titles(&test.history.search(&query).unwrap())
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };

        assert_eq!(search("watch?v=dQw4w9WgXcQ"), ["First Clip"]);
        assert_eq!(search("artworks/99887766"), ["Landscape Sketch"]);
        assert_eq!(search("instagram.com"), ["Spring Photos"]);
        assert_eq!(search("pixiv"), ["Landscape Sketch"]);
        assert_eq!(search("funny-cat"), ["First Clip"]);
        assert_eq!(search(r"Media\Clips"), ["First Clip"]);
        assert_eq!(search("shot_02.png"), ["Spring Photos"]);
        assert_eq!(search("bonus_album"), ["Spring Photos"]);
        assert_eq!(search("bravo shot_02"), ["Spring Photos"]);
        assert_eq!(search("clips youtube"), ["First Clip"]);
        assert_eq!(search("100%"), ["First Clip"]);
        assert_eq!(search("_100"), ["First Clip"]);
        assert_eq!(search("pixiv cover.jpg"), Vec::<String>::new());
    }

    #[test]
    fn filters_by_site_and_preset() {
        let test = TestHistory::new();
        test.history
            .record(
                &video("youtube", "1", "A", "x", 1.0),
                &download("Best Video", 1, 1),
            )
            .unwrap();
        test.history
            .record(
                &video("youtube", "1", "A", "x", 1.0),
                &download("Best Audio", 2, 1),
            )
            .unwrap();
        test.history
            .record(
                &video("soundcloud", "2", "B", "x", 1.0),
                &download("Best Audio", 3, 1),
            )
            .unwrap();
        test.history
            .record(
                &video("youtube", "3", "C", "x", 1.0),
                &download("1080p MP4", 4, 1),
            )
            .unwrap();

        let query = |site: Option<&str>, preset: Option<&str>| HistoryQuery {
            site: site.map(str::to_owned),
            preset: preset.map(str::to_owned),
            sort: HistorySort::Title,
            ..HistoryQuery::default()
        };
        assert_eq!(
            titles(&test.history.search(&query(Some("youtube"), None)).unwrap()),
            ["A", "C"]
        );
        assert_eq!(
            titles(
                &test
                    .history
                    .search(&query(None, Some("Best Video")))
                    .unwrap()
            ),
            ["A"]
        );
        assert_eq!(
            titles(
                &test
                    .history
                    .search(&query(None, Some("Best Audio")))
                    .unwrap()
            ),
            ["A", "B"]
        );
        assert_eq!(
            titles(
                &test
                    .history
                    .search(&query(Some("soundcloud"), Some("Best Video")))
                    .unwrap()
            )
            .len(),
            0
        );
    }

    #[test]
    fn sorts_by_any_column_both_ways() {
        let test = TestHistory::new();
        test.history
            .record(
                &video("youtube", "1", "beta", "Zed", 30.0),
                &download("p", 300, 2),
            )
            .unwrap();
        test.history
            .record(
                &video("vimeo", "2", "Alpha", "amy", 10.0),
                &download("p", 100, 3),
            )
            .unwrap();
        test.history
            .record(
                &video("dailymotion", "3", "gamma", "Bob", 20.0),
                &download("p", 200, 1),
            )
            .unwrap();
        let sorted = |sort: HistorySort, descending: bool| {
            let query = HistoryQuery {
                sort,
                descending,
                ..HistoryQuery::default()
            };
            titles(&test.history.search(&query).unwrap())
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };

        assert_eq!(
            sorted(HistorySort::Title, false),
            ["Alpha", "beta", "gamma"],
            "ignoring case"
        );
        assert_eq!(sorted(HistorySort::Title, true), ["gamma", "beta", "Alpha"]);
        assert_eq!(
            sorted(HistorySort::Uploader, false),
            ["Alpha", "gamma", "beta"]
        );
        assert_eq!(sorted(HistorySort::Site, false), ["gamma", "Alpha", "beta"]);
        assert_eq!(
            sorted(HistorySort::Duration, false),
            ["Alpha", "gamma", "beta"]
        );
        assert_eq!(
            sorted(HistorySort::Downloaded, true),
            ["beta", "gamma", "Alpha"]
        );
        assert_eq!(sorted(HistorySort::Size, false), ["gamma", "beta", "Alpha"]);
    }

    /// Records a video downloaded to `file_path` at `downloaded_at`, titled after its ID.
    fn record_at(
        test: &TestHistory,
        site: &str,
        id: &str,
        uploader: Option<&str>,
        file_path: &str,
        at: i64,
    ) {
        let mut subject = video(site, id, id, "", 1.0);
        subject.uploader = uploader.map(str::to_owned);
        let mut saved = download("p", at, 1);
        saved.file_path = file_path.to_owned();
        test.history.record(&subject, &saved).unwrap();
    }

    fn grouped(
        test: &TestHistory,
        group: HistoryGroup,
        sort: HistorySort,
        descending: bool,
    ) -> GroupedTitles {
        let query = HistoryQuery {
            group,
            sort,
            descending,
            ..HistoryQuery::default()
        };
        let groups = test.history.groups(&query).unwrap();
        let titles = titles(&test.history.search(&query).unwrap())
            .into_iter()
            .map(str::to_owned)
            .collect();
        let ids = test.history.ids(&query).unwrap();
        assert_eq!(
            ids,
            test.history
                .search(&query)
                .unwrap()
                .iter()
                .map(|video| video.id)
                .collect::<Vec<_>>(),
            "Select All takes them in the same order"
        );
        GroupedTitles { groups, titles }
    }

    struct GroupedTitles {
        groups: Vec<HistoryGroupCount>,
        titles: Vec<String>,
    }

    fn group(key: Option<&str>, label: Option<&str>, count: u32) -> HistoryGroupCount {
        HistoryGroupCount {
            key: key.map(str::to_owned),
            label: label.map(str::to_owned),
            count,
        }
    }

    #[test]
    fn groups_come_together_in_their_order_each_sorted_within() {
        let test = TestHistory::new();
        record_at(
            &test,
            "youtube",
            "a",
            Some("Zed"),
            r"D:\Videos\Zed\a.mkv",
            100,
        );
        record_at(&test, "vimeo", "b", Some("amy"), r"D:\Videos\b.mkv", 300);
        record_at(&test, "youtube", "c", Some("Amy"), r"d:\videos\c.mkv", 200);
        record_at(&test, "youtube", "d", None, "D:/Music/d.opus", 400);

        let by_site = grouped(&test, HistoryGroup::Site, HistorySort::Downloaded, true);
        assert_eq!(
            by_site.groups,
            [
                group(Some("vimeo.com"), Some("vimeo"), 1),
                group(Some("youtube.com"), Some("youtube"), 3)
            ]
        );
        assert_eq!(
            by_site.titles,
            ["b", "d", "c", "a"],
            "newest first within each"
        );

        let by_uploader = grouped(&test, HistoryGroup::Uploader, HistorySort::Title, false);
        assert_eq!(
            by_uploader.groups,
            [
                group(Some("amy"), Some("Amy"), 2),
                group(Some("zed"), Some("Zed"), 1),
                group(None, None, 1),
            ],
            "ignoring case, the videos without one last"
        );
        assert_eq!(by_uploader.titles, ["b", "c", "a", "d"]);

        let by_folder = grouped(&test, HistoryGroup::Destination, HistorySort::Title, true);
        assert_eq!(
            by_folder.groups,
            [
                group(Some("d:/music"), Some("D:/Music"), 1),
                group(Some(r"d:\videos"), Some(r"D:\Videos"), 2),
                group(Some(r"d:\videos\zed"), Some(r"D:\Videos\Zed"), 1),
            ],
            "the folders of the files, ignoring case"
        );
        assert_eq!(by_folder.titles, ["d", "c", "b", "a"]);
    }

    #[test]
    fn months_come_newest_first_unless_sorted_oldest_first() {
        let test = TestHistory::new();
        // Mid-month at noon, so every time zone puts them in the same months.
        let january = 1_705_320_000; // 2024-01-15 12:00 UTC
        let march = 1_710_504_000; // 2024-03-15 12:00 UTC
        record_at(&test, "youtube", "a", None, r"C:\a.mkv", january);
        record_at(&test, "youtube", "b", None, r"C:\b.mkv", march);
        record_at(&test, "youtube", "c", None, r"C:\c.mkv", march + 60);

        let newest = grouped(&test, HistoryGroup::Month, HistorySort::Title, false);
        assert_eq!(
            newest.groups,
            [
                group(Some("2024-03"), Some("2024-03"), 2),
                group(Some("2024-01"), Some("2024-01"), 1)
            ]
        );
        assert_eq!(newest.titles, ["b", "c", "a"]);

        let oldest = grouped(&test, HistoryGroup::Month, HistorySort::Downloaded, false);
        assert_eq!(oldest.titles, ["a", "b", "c"]);
        assert_eq!(oldest.groups[0].key.as_deref(), Some("2024-01"));
    }

    #[test]
    fn ungrouped_has_no_groups() {
        let test = TestHistory::new();
        record_at(&test, "youtube", "a", None, r"C:\a.mkv", 1);
        assert!(
            test.history
                .groups(&HistoryQuery::default())
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn lists_the_sites_and_presets_to_filter_by() {
        let test = TestHistory::new();
        test.history
            .record(
                &video("youtube", "1", "A", "x", 1.0),
                &download("Best Video", 1, 1),
            )
            .unwrap();
        test.history
            .record(
                &video("soundcloud", "2", "B", "x", 1.0),
                &download("audio mp3", 2, 1),
            )
            .unwrap();
        test.history
            .record(
                &video("youtube", "3", "C", "x", 1.0),
                &download("Best Video", 3, 1),
            )
            .unwrap();

        let filters = test.history.filters().unwrap();
        let sites: Vec<_> = filters
            .sites
            .iter()
            .map(|site| (site.site.as_str(), site.site_name.as_str()))
            .collect();
        assert_eq!(
            sites,
            [("soundcloud.com", "soundcloud"), ("youtube.com", "youtube")]
        );
        assert_eq!(
            filters.presets,
            ["audio mp3", "Best Video"],
            "ignoring case"
        );
    }

    #[test]
    fn sorts_by_preset() {
        let test = TestHistory::new();
        test.history
            .record(
                &video("youtube", "1", "A", "x", 1.0),
                &download("MP3", 1, 1),
            )
            .unwrap();
        test.history
            .record(
                &video("youtube", "2", "B", "x", 1.0),
                &download("best video", 2, 1),
            )
            .unwrap();
        let query = HistoryQuery {
            sort: HistorySort::Preset,
            ..HistoryQuery::default()
        };
        assert_eq!(titles(&test.history.search(&query).unwrap()), ["B", "A"]);
    }

    #[test]
    fn finds_a_downloads_file_only_while_it_exists() {
        let test = TestHistory::new();
        let file = test.folder.path().join("video.mkv");
        fs::write(&file, b"video").unwrap();
        let mut saved = download("p", 1, 5);
        saved.file_path = file.display().to_string();
        let id = test
            .history
            .record(&video("youtube", "a", "A", "x", 1.0), &saved)
            .unwrap();

        assert_eq!(test.history.download_path(id), Ok(file.clone()));
        assert!(
            test.history
                .last_download("youtube", "a")
                .unwrap()
                .unwrap()
                .file_exists
        );
        fs::remove_file(&file).unwrap();
        assert!(matches!(
            test.history.download_path(id),
            Err(HistoryError::FileMissing { .. })
        ));
        assert_eq!(test.history.download_path(999), Err(HistoryError::NotFound));
    }

    #[test]
    fn counts_a_sites_recent_files() {
        let test = TestHistory::new();
        let mut post = video("instagram", "Abc123", "A post", "someone", 0.0);
        post.post = Some(PostContents {
            images: 2,
            videos: 1,
            others: 0,
        });
        let three_files = NewDownload {
            files: ["1.jpg", "2.mp4", "3.jpg"]
                .iter()
                .map(|name| SavedFile {
                    path: (*name).to_owned(),
                    size: Some(5),
                })
                .collect(),
            ..download("", 200, 15)
        };
        test.history.record(&post, &three_files).unwrap();
        let reel = video("instagram", "Reel1", "A reel", "someone", 9.0);
        test.history
            .record(&reel, &download("Best Video", 300, 5))
            .unwrap();
        test.history
            .record(&reel, &download("Best Video", 50, 5))
            .unwrap();
        let other = video("youtube", "a", "A video", "someone", 9.0);
        test.history
            .record(&other, &download("Best Video", 250, 5))
            .unwrap();

        assert_eq!(
            test.history.recent_downloads("instagram", 100).unwrap(),
            [(200, 3), (300, 1)],
            "a post's files, one for a video, only since then and only that site's"
        );
    }

    #[test]
    fn keeps_every_file_of_a_post() {
        let test = TestHistory::new();
        let files: Vec<PathBuf> = ["1.jpg", "2.mp4", "3.jpg"]
            .iter()
            .map(|name| test.folder.path().join(name))
            .collect();
        for file in &files {
            fs::write(file, b"image").unwrap();
        }
        let mut post = video("instagram", "Abc123", "A post", "someone", 0.0);
        post.duration_seconds = None;
        post.post = Some(PostContents {
            images: 2,
            videos: 1,
            others: 0,
        });
        let saved = NewDownload {
            preset: String::new(),
            file_path: files[0].display().to_string(),
            files: files
                .iter()
                .map(|file| SavedFile {
                    path: file.display().to_string(),
                    size: Some(5),
                })
                .collect(),
            file_size: Some(15),
            format: None,
            downloaded_at: 1,
            origin: HistoryOrigin::Tsundoku,
            kind: DownloadKind::Post,
            share_paths: Vec::new(),
            rule_details: Default::default(),
        };
        let id = test.history.record(&post, &saved).unwrap();

        let found = test.history.search(&HistoryQuery::default()).unwrap();
        assert_eq!(found[0].video.post, post.post, "what the post held is kept");
        assert_eq!(found[0].last_download.file_count, 3);
        assert_eq!(
            test.history.filters().unwrap().presets,
            Vec::<String>::new(),
            "a post's empty preset isn't a filter"
        );

        let listed = test.history.files_of(id).unwrap();
        assert_eq!(
            listed.iter().map(|file| file.position).collect::<Vec<_>>(),
            [0, 1, 2]
        );
        assert!(
            listed
                .iter()
                .all(|file| file.exists && file.size == Some(5))
        );
        assert_eq!(test.history.file_path(id, 1), Ok(files[1].clone()));
        fs::remove_file(&files[2]).unwrap();
        assert!(!test.history.files_of(id).unwrap()[2].exists);
        assert!(matches!(
            test.history.file_path(id, 2),
            Err(HistoryError::FileMissing { .. })
        ));
        assert_eq!(test.history.file_path(id, 7), Err(HistoryError::NotFound));

        test.history.forget(found[0].id).unwrap();
        assert_eq!(
            test.history.files_of(id),
            Err(HistoryError::NotFound),
            "forgotten with its video"
        );
    }

    fn carousel() -> VideoInfo {
        VideoInfo {
            post: Some(PostContents {
                images: 2,
                videos: 2,
                others: 0,
            }),
            post_files: (1..=4)
                .map(|number| crate::metadata::PostFile {
                    number,
                    video: number > 2,
                    thumbnail_url: None,
                    picked: true,
                    name: None,
                    size: None,
                })
                .collect(),
            ..video("instagram", "Abc", "A carousel", "someone", 0.0)
        }
    }

    fn saved(paths: &[&str]) -> NewDownload {
        NewDownload {
            file_path: paths[0].to_owned(),
            files: paths
                .iter()
                .map(|path| SavedFile {
                    path: (*path).to_owned(),
                    size: Some(1),
                })
                .collect(),
            ..download("", 1, 2)
        }
    }

    fn picking(post: &VideoInfo, numbers: &[u32]) -> VideoInfo {
        let mut picked = post.clone();
        for file in &mut picked.post_files {
            file.picked = numbers.contains(&file.number);
        }
        picked
    }

    #[test]
    fn adds_up_what_downloads_took_of_a_post() {
        let test = TestHistory::new();
        let post = carousel();
        let id = |video: &VideoInfo| (video.site.clone(), video.video_id.clone());
        let taken = |video: &VideoInfo| {
            test.history
                .partly_taken(&[id(video)])
                .unwrap()
                .get(&id(video))
                .map(|partly| (partly.taken, partly.total))
        };
        assert_eq!(taken(&post), None, "never downloaded");

        test.history
            .record(&picking(&post, &[1]), &saved(&[r"C:\a 1.jpg"]))
            .unwrap();
        assert_eq!(taken(&post), Some((1, 4)));
        // Two more, one of them again.
        test.history
            .record(
                &picking(&post, &[1, 3]),
                &saved(&[r"C:\a 1 (2).jpg", r"C:\a 3.mp4"]),
            )
            .unwrap();
        assert_eq!(taken(&post), Some((2, 4)));
        test.history
            .record(
                &picking(&post, &[2, 4]),
                &saved(&[r"C:\a 2.jpg", r"C:\a 4.mp4"]),
            )
            .unwrap();
        assert_eq!(taken(&post), None, "every one is there now");

        // A .zip beside the images isn't one of them, whether it was taken or not.
        let with_zip = VideoInfo {
            video_id: "Zip".to_owned(),
            post: Some(PostContents {
                images: 3,
                videos: 0,
                others: 1,
            }),
            ..carousel()
        };
        test.history
            .record(
                &picking(&with_zip, &[1, 4]),
                &saved(&[r"C:\z 1.jpg", r"C:\z 4.zip"]),
            )
            .unwrap();
        assert_eq!(taken(&with_zip), Some((1, 3)));

        // Taken before numbers were kept, or with files that don't match its list: nobody knows which.
        let older = VideoInfo {
            video_id: "Old".to_owned(),
            ..carousel()
        };
        test.history
            .record(&picking(&older, &[1, 2, 3]), &saved(&[r"C:\o 1.jpg"]))
            .unwrap();
        assert_eq!(taken(&older), None);

        // Many at once.
        let both = test
            .history
            .partly_taken(&[id(&post), id(&with_zip), id(&older), id(&with_zip)])
            .unwrap();
        assert_eq!(both.len(), 1);
    }

    #[test]
    fn knows_which_files_of_a_post_were_left_out() {
        let test = TestHistory::new();
        let post = carousel();
        assert_eq!(
            test.history.left_out_files(&post),
            Ok(None),
            "never downloaded"
        );

        let first = test
            .history
            .record(
                &picking(&post, &[1, 3]),
                &saved(&[r"C:\a 1.jpg", r"C:\a 3.mp4"]),
            )
            .unwrap();
        assert_eq!(test.history.left_out_files(&post), Ok(Some(vec![2, 4])));
        let numbers: Vec<Option<u32>> = test
            .history
            .database
            .lock()
            .prepare("SELECT post_number FROM download_files WHERE download = ?1 ORDER BY position")
            .unwrap()
            .query_map([first], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(numbers, [Some(1), Some(3)]);

        test.history
            .record(&picking(&post, &[4]), &saved(&[r"C:\a 4.mp4"]))
            .unwrap();
        assert_eq!(
            test.history.left_out_files(&post),
            Ok(Some(vec![2])),
            "what every download took counts"
        );

        test.history
            .record(&picking(&post, &[2]), &saved(&[r"C:\a 2.jpg"]))
            .unwrap();
        assert_eq!(test.history.left_out_files(&post), Ok(None), "all taken");
    }

    fn shared_folder() -> VideoInfo {
        let paths = [
            "Pack/a.zip",
            "Pack/Sub/b.zip",
            "Pack/Sub/c.zip",
            "Pack/d.txt",
        ];
        VideoInfo {
            files: Some(FileContents {
                count: 4,
                bytes: 40,
            }),
            shared_files: paths
                .iter()
                .map(|path| crate::metadata::SharedFile {
                    path: (*path).to_owned(),
                    size: 10,
                    picked: true,
                    thumbnail_url: None,
                })
                .collect(),
            ..video("mega", "Pack", "Pack", "someone", 0.0)
        }
    }

    /// A download of the shared folder's files at `paths`, as the queue records it.
    fn saved_shared(paths: &[&str]) -> NewDownload {
        NewDownload {
            file_path: format!(r"C:\{}", paths[0]),
            files: paths
                .iter()
                .map(|path| SavedFile {
                    path: format!(r"C:\{path}"),
                    size: Some(10),
                })
                .collect(),
            kind: DownloadKind::File,
            share_paths: paths.iter().map(|path| (*path).to_owned()).collect(),
            rule_details: Default::default(),
            ..download("", 1, 20)
        }
    }

    #[test]
    fn knows_which_files_of_a_shared_folder_were_left_out() {
        let test = TestHistory::new();
        let folder = shared_folder();
        assert_eq!(
            test.history.left_out_shared_files(&folder),
            Ok(None),
            "never downloaded"
        );

        let first = test
            .history
            .record(&folder, &saved_shared(&["Pack/a.zip", "Pack/Sub/c.zip"]))
            .unwrap();
        assert_eq!(
            test.history.left_out_shared_files(&folder),
            Ok(Some(vec![1, 3]))
        );
        let paths: Option<String> = test
            .history
            .database
            .lock()
            .query_row(
                "SELECT share_paths FROM downloads WHERE id = ?1",
                [first],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(paths.as_deref(), Some(r#"["Pack/a.zip","Pack/Sub/c.zip"]"#));

        test.history
            .record(&folder, &saved_shared(&["Pack/d.txt"]))
            .unwrap();
        assert_eq!(
            test.history.left_out_shared_files(&folder),
            Ok(Some(vec![1])),
            "what every download took counts"
        );

        // The owner added a file since: it wasn't downloaded either.
        let mut grown = folder.clone();
        grown.shared_files.push(crate::metadata::SharedFile {
            path: "Pack/e.zip".to_owned(),
            size: 10,
            picked: true,
            thumbnail_url: None,
        });
        assert_eq!(
            test.history.left_out_shared_files(&grown),
            Ok(Some(vec![1, 4]))
        );

        test.history
            .record(&folder, &saved_shared(&["Pack/Sub/b.zip"]))
            .unwrap();
        assert_eq!(
            test.history.left_out_shared_files(&folder),
            Ok(None),
            "all taken"
        );
        assert_eq!(test.history.left_out_files(&folder), Ok(None), "not a post");
    }

    #[test]
    fn a_shared_folder_downloaded_before_its_paths_were_kept_left_nothing_out() {
        let test = TestHistory::new();
        let folder = shared_folder();
        // Downloads made before 0.1.132 kept no path in the share, and took the whole folder.
        test.history
            .record(
                &folder,
                &NewDownload {
                    kind: DownloadKind::File,
                    ..saved(&[r"C:\Pack\a.zip", r"C:\Pack\Sub\b.zip"])
                },
            )
            .unwrap();
        test.history
            .record(&folder, &saved_shared(&["Pack/a.zip"]))
            .unwrap();
        assert_eq!(test.history.left_out_shared_files(&folder), Ok(None));

        let unlisted = VideoInfo {
            shared_files: Vec::new(),
            video_id: "Other".to_owned(),
            ..folder
        };
        test.history
            .record(&unlisted, &saved_shared(&["Pack/a.zip"]))
            .unwrap();
        assert_eq!(
            test.history.left_out_shared_files(&unlisted),
            Ok(None),
            "a link that lists no files"
        );
    }

    #[test]
    fn a_post_downloaded_without_its_files_listed_left_nothing_out() {
        let test = TestHistory::new();
        let listed = carousel();
        let unlisted = VideoInfo {
            post_files: Vec::new(),
            ..listed.clone()
        };
        test.history
            .record(&unlisted, &saved(&[r"C:\a.jpg", r"C:\b.jpg"]))
            .unwrap();
        assert_eq!(test.history.left_out_files(&listed), Ok(None));
        assert_eq!(
            test.history.left_out_files(&unlisted),
            Ok(None),
            "nothing to compare with"
        );

        // A post whose files don't match what was picked in count (it changed since it was read) isn't numbered.
        let other = VideoInfo {
            video_id: "Other".to_owned(),
            ..picking(&listed, &[1, 2])
        };
        test.history
            .record(&other, &saved(&[r"C:\o 1.jpg"]))
            .unwrap();
        let other_listed = VideoInfo {
            video_id: "Other".to_owned(),
            ..listed
        };
        assert_eq!(test.history.left_out_files(&other_listed), Ok(None));
    }

    #[test]
    fn keeps_what_a_file_hosts_link_held() {
        let test = TestHistory::new();
        let files: Vec<PathBuf> = ["Pack/a.zip", "Pack/b.zip"]
            .iter()
            .map(|name| test.folder.path().join(name))
            .collect();
        fs::create_dir_all(test.folder.path().join("Pack")).unwrap();
        for file in &files {
            fs::write(file, b"zip").unwrap();
        }
        let mut share = video("mega", "AbCdEf12", "Pack", "", 0.0);
        share.uploader = None;
        share.duration_seconds = None;
        share.files = Some(FileContents { count: 2, bytes: 6 });
        let saved = NewDownload {
            preset: String::new(),
            file_path: files[0].display().to_string(),
            files: files
                .iter()
                .map(|file| SavedFile {
                    path: file.display().to_string(),
                    size: Some(3),
                })
                .collect(),
            file_size: Some(6),
            format: None,
            downloaded_at: 1,
            origin: HistoryOrigin::Tsundoku,
            kind: DownloadKind::File,
            share_paths: Vec::new(),
            rule_details: Default::default(),
        };
        let id = test.history.record(&share, &saved).unwrap();

        let found = test.history.search(&HistoryQuery::default()).unwrap();
        assert_eq!(found[0].video.files, share.files);
        assert_eq!(found[0].video.post, None);
        assert_eq!(found[0].last_download.file_count, 2);
        assert_eq!(test.history.files_of(id).unwrap().len(), 2);
    }

    /// Fills a history with `count` videos, a third of them Instagram posts of 1 to 8 files and a tenth of the rest
    /// downloaded twice, over three years. Their files are made in `files_folder`, except one in ten, which is missing.
    fn seed(history: &History, files_folder: &Path, count: usize) {
        const WORDS: [&str; 16] = [
            "zoo", "cats", "tour", "live", "remix", "trailer", "review", "guide", "music",
            "travel", "sunset", "city", "night", "cooking", "dance", "story",
        ];
        let mut connection = history.database.lock();
        let transaction = connection.transaction().unwrap();
        for index in 0..count {
            let is_post = index % 3 == 0;
            let (site, site_name) = if is_post {
                ("instagram", "Instagram")
            } else {
                [
                    ("youtube", "YouTube"),
                    ("vimeo", "Vimeo"),
                    ("soundcloud", "SoundCloud"),
                ][index % 3]
            };
            let url = format!("https://{site}.com/id{index}");
            let canonical = crate::sites::canonical_site(site, site_name, &url);
            let title = format!(
                "{} {} {} #{index}",
                WORDS[index % 16],
                WORDS[(index / 16) % 16],
                WORDS[(index / 7) % 16]
            );
            let downloaded_at = 1_700_000_000 + (index as i64 * 18_917) % 94_000_000;
            let video_row: i64 = transaction
                .query_row(
                    "INSERT INTO videos (site, site_name, canonical_site, site_stem, video_id, url, title, uploader,
                        duration_seconds, upload_date, thumbnail_url, best_height, first_downloaded_at, post_images,
                        post_videos)
                    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, '2024-01-01', ?10, ?11, ?12, ?13, ?14) RETURNING id",
                    params![
                        site,
                        site_name,
                        canonical.key,
                        canonical.stem,
                        format!("id{index}"),
                        url,
                        title,
                        format!("uploader{}", index % 200),
                        (!is_post).then_some(30.0 + (index % 600) as f64),
                        format!("https://example.com/{index}.jpg"),
                        (!is_post).then_some(1080),
                        downloaded_at,
                        is_post.then_some(1 + index as i64 % 5),
                        is_post.then_some(index as i64 % 3),
                    ],
                    |row| row.get(0),
                )
                .unwrap();
            let file_count = if is_post { 1 + index % 8 } else { 1 };
            let downloads = if !is_post && index % 10 == 1 { 2 } else { 1 };
            for download in 0..downloads {
                let paths: Vec<String> = (0..file_count)
                    .map(|file| {
                        files_folder
                            .join(format!("{index}-{download}-{file}.bin"))
                            .display()
                            .to_string()
                    })
                    .collect();
                if index % 10 != 7 {
                    for path in &paths {
                        fs::write(path, b"x").unwrap();
                    }
                }
                let download_id: i64 = transaction
                    .query_row(
                        "INSERT INTO downloads (video, preset, file_path, file_size, format, downloaded_at, kind)
                        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) RETURNING id",
                        params![
                            video_row,
                            if is_post { "" } else if download == 0 { "Best Video" } else { "Best Audio" },
                            paths[0],
                            1_000_000 + index as i64,
                            (!is_post).then_some("1080p · avc1 + mp4a"),
                            downloaded_at + download as i64 * 1000,
                            if is_post { "post" } else if download == 0 { "video" } else { "audio" },
                        ],
                        |row| row.get(0),
                    )
                    .unwrap();
                if is_post {
                    for (position, path) in paths.iter().enumerate() {
                        transaction
                            .execute(
                                "INSERT INTO download_files (download, position, file_path, file_size)
                                VALUES (?1, ?2, ?3, 1)",
                                params![download_id, position as i64, path],
                            )
                            .unwrap();
                    }
                }
            }
        }
        transaction.commit().unwrap();
    }

    /// The median time of `runs` calls, in milliseconds.
    fn median_milliseconds(runs: usize, mut action: impl FnMut()) -> f64 {
        let mut times: Vec<f64> = (0..runs)
            .map(|_| {
                let started = std::time::Instant::now();
                action();
                started.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        times.sort_by(f64::total_cmp);
        times[runs / 2]
    }

    /// How long the history view's queries take with 5,000 videos. Run with
    /// `cargo test -p tsundoku-core --release history::tests::measure_at_scale -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn measure_at_scale() {
        let test = TestHistory::new();
        let files = tempfile::tempdir().unwrap();
        seed(&test.history, files.path(), 5000);
        let query = |search: Option<&str>, sort: HistorySort| HistoryQuery {
            search: search.map(str::to_owned),
            sort,
            descending: true,
            ..HistoryQuery::default()
        };
        for (name, query) in [
            (
                "everything, newest first",
                query(None, HistorySort::Downloaded),
            ),
            (
                "search \"zoo\"",
                query(Some("zoo"), HistorySort::Downloaded),
            ),
            (
                "search \"zoo cats\"",
                query(Some("zoo cats"), HistorySort::Downloaded),
            ),
            ("everything, by title", query(None, HistorySort::Title)),
            ("everything, by size", query(None, HistorySort::Size)),
            (
                "only posts",
                HistoryQuery {
                    kind: Some(DownloadKind::Post),
                    ..query(None, HistorySort::Downloaded)
                },
            ),
            (
                "only missing files (each first page checks them all)",
                HistoryQuery {
                    files: Some(FileState::Missing),
                    ..query(None, HistorySort::Downloaded)
                },
            ),
            (
                "downloaded in a year",
                HistoryQuery {
                    downloaded_from: Some(1_700_000_000),
                    downloaded_until: Some(1_731_536_000),
                    ..query(None, HistorySort::Downloaded)
                },
            ),
        ] {
            let mut found = 0;
            let whole =
                median_milliseconds(9, || found = test.history.search(&query).unwrap().len());
            let first_page = median_milliseconds(9, || {
                test.history.page(&query, 0, 100).unwrap();
            });
            let last_page = median_milliseconds(9, || {
                test.history
                    .page(&query, found.saturating_sub(100) as u32, 100)
                    .unwrap();
            });
            println!(
                "{name}: {found} videos; all at once {whole:.1} ms, first page {first_page:.1} ms, last page {last_page:.1} ms"
            );
        }
        // Every file in one folder, listed once; then a folder per uploader's few files, each asked about.
        let mut size = HistorySize::default();
        let listed = median_milliseconds(9, || {
            size = test
                .history
                .size(&query(None, HistorySort::Downloaded))
                .unwrap();
        });
        println!(
            "size on disk: {} files ({} missing), {listed:.1} ms",
            size.files, size.missing
        );
        let scattered: Vec<String> = (0..size.files + size.missing)
            .map(|index| {
                let folder = files.path().join(format!("folder{}", index / 3));
                fs::create_dir_all(&folder).unwrap();
                let path = folder.join(format!("{index}.bin"));
                fs::write(&path, b"x").unwrap();
                path.display().to_string()
            })
            .collect();
        let one_by_one = median_milliseconds(9, || {
            size_on_disk(&scattered);
        });
        println!(
            "size on disk, 3 files a folder: {} files, {one_by_one:.1} ms",
            scattered.len()
        );
    }

    #[test]
    fn pages_through_the_history_in_order_with_its_total() {
        let test = TestHistory::new();
        // Equal titles and dates, so the order rests on the video's row ID across page boundaries.
        for index in 0..7 {
            test.history
                .record(
                    &video("youtube", &index.to_string(), "Same", "x", 1.0),
                    &download("p", 1, 1),
                )
                .unwrap();
        }
        test.history
            .record(
                &video("vimeo", "other", "Other", "x", 1.0),
                &download("p", 1, 1),
            )
            .unwrap();
        let query = HistoryQuery {
            site: Some("youtube".to_owned()),
            sort: HistorySort::Title,
            ..HistoryQuery::default()
        };
        let whole: Vec<i64> = test
            .history
            .search(&query)
            .unwrap()
            .iter()
            .map(|video| video.id)
            .collect();
        let mut paged = Vec::new();
        for offset in [0, 3, 6] {
            let page = test.history.page(&query, offset, 3).unwrap();
            assert_eq!(page.total, 7, "the total counts every page, filtered");
            paged.extend(page.videos.iter().map(|video| video.id));
        }
        assert_eq!(paged, whole, "pages neither repeat nor skip a video");
        let past_the_end = test.history.page(&query, 9, 3).unwrap();
        assert!(past_the_end.videos.is_empty());
        assert_eq!(past_the_end.total, 7);
    }

    /// Records a video of `kind` downloaded at `downloaded_at`, its file made in the test's folder unless `missing`.
    fn record_kind(
        test: &TestHistory,
        video_id: &str,
        kind: DownloadKind,
        downloaded_at: i64,
        missing: bool,
    ) -> i64 {
        let mut subject = video("youtube", video_id, video_id, "x", 1.0);
        match kind {
            DownloadKind::Post => {
                subject.post = Some(PostContents {
                    images: 1,
                    videos: 0,
                    others: 0,
                })
            }
            DownloadKind::File => subject.files = Some(FileContents { count: 1, bytes: 1 }),
            _ => {}
        }
        let file = test.folder.path().join(format!("{video_id}.bin"));
        if !missing {
            fs::write(&file, b"x").unwrap();
        }
        let mut saved = download("p", downloaded_at, 1);
        saved.file_path = file.display().to_string();
        saved.kind = kind;
        test.history.record(&subject, &saved).unwrap();
        test.history
            .search(&HistoryQuery::default())
            .unwrap()
            .iter()
            .find(|found| found.video.video_id == video_id)
            .unwrap()
            .id
    }

    fn sorted_titles(test: &TestHistory, query: HistoryQuery) -> Vec<String> {
        let query = HistoryQuery {
            sort: HistorySort::Title,
            ..query
        };
        titles(&test.history.search(&query).unwrap())
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn filters_by_kind() {
        let test = TestHistory::new();
        record_kind(&test, "a-video", DownloadKind::Video, 1, false);
        record_kind(&test, "b-audio", DownloadKind::Audio, 2, false);
        record_kind(&test, "c-post", DownloadKind::Post, 3, false);
        record_kind(&test, "d-file", DownloadKind::File, 4, false);
        // Downloaded again as audio: it's both.
        let mut again = download("Best Audio", 5, 1);
        again.kind = DownloadKind::Audio;
        test.history
            .record(&video("youtube", "a-video", "a-video", "x", 1.0), &again)
            .unwrap();

        let of_kind = |kind| {
            sorted_titles(
                &test,
                HistoryQuery {
                    kind: Some(kind),
                    ..HistoryQuery::default()
                },
            )
        };
        assert_eq!(of_kind(DownloadKind::Video), ["a-video"]);
        assert_eq!(of_kind(DownloadKind::Audio), ["a-video", "b-audio"]);
        assert_eq!(of_kind(DownloadKind::Post), ["c-post"]);
        assert_eq!(of_kind(DownloadKind::File), ["d-file"]);
    }

    #[test]
    fn filters_by_when_it_was_last_downloaded() {
        let test = TestHistory::new();
        record_kind(&test, "a", DownloadKind::Video, 100, false);
        record_kind(&test, "b", DownloadKind::Video, 200, false);
        record_kind(&test, "c", DownloadKind::Video, 300, false);
        // Its latest download is the one that counts.
        test.history
            .record(
                &video("youtube", "a", "a", "x", 1.0),
                &download("p", 400, 1),
            )
            .unwrap();
        let between = |from: Option<i64>, until: Option<i64>| {
            sorted_titles(
                &test,
                HistoryQuery {
                    downloaded_from: from,
                    downloaded_until: until,
                    ..HistoryQuery::default()
                },
            )
        };
        assert_eq!(between(Some(200), None), ["a", "b", "c"]);
        assert_eq!(between(Some(201), None), ["a", "c"]);
        assert_eq!(between(None, Some(300)), ["b"], "the end is left out");
        assert_eq!(between(Some(250), Some(350)), ["c"]);
    }

    #[test]
    fn filters_by_the_watched_source_that_met_it() {
        let test = TestHistory::new();
        for id in ["a", "b", "c"] {
            record_kind(&test, id, DownloadKind::Video, 1, false);
        }
        {
            let connection = test.history.database.lock();
            connection
                .execute_batch(
                    "INSERT INTO watched_sources (id, url, kind, name, site_name, added_at)
                        VALUES (1, 'one', 'channel', 'One', 'youtube.com', 0), (2, 'two', 'channel', 'Two', 'youtube.com', 0);
                    INSERT INTO watched_items (source, site, item_id, video, state, first_seen_at, position) VALUES
                        (1, 'youtube', 'a', '{}', 'queued', 0, 0),
                        (1, 'youtube', 'c', '{}', 'seen', 0, 1),
                        (1, 'youtube', 'never-downloaded', '{}', 'new', 0, 2),
                        (1, 'vimeo', 'b', '{}', 'seen', 0, 3),
                        (2, 'youtube', 'b', '{}', 'seen', 0, 0);",
                )
                .unwrap();
        }
        let of_source = |source| {
            sorted_titles(
                &test,
                HistoryQuery {
                    watched_source: Some(source),
                    ..HistoryQuery::default()
                },
            )
        };
        assert_eq!(of_source(1), ["a", "c"], "by site and ID, downloaded only");
        assert_eq!(of_source(2), ["b"]);
        assert!(of_source(3).is_empty());
    }

    #[test]
    fn moves_the_files_of_videos_and_posts_and_records_where_they_went() {
        let test = TestHistory::new();
        let video_row = record_kind(&test, "clip", DownloadKind::Video, 1, false);
        let missing_row = record_kind(&test, "gone", DownloadKind::Video, 2, true);

        let post_folder = test.folder.path().join("instagram");
        fs::create_dir_all(post_folder.join("Sub")).unwrap();
        let first = post_folder.join("1.jpg");
        let second = post_folder.join("Sub").join("2.jpg");
        fs::write(&first, b"1").unwrap();
        fs::write(&second, b"2").unwrap();
        let mut saved = download("p", 3, 2);
        saved.file_path = first.display().to_string();
        saved.files = [&first, &second]
            .map(|path| SavedFile {
                path: path.display().to_string(),
                size: Some(1),
            })
            .to_vec();
        saved.kind = DownloadKind::Post;
        let post = video("instagram", "Post1", "Post", "natgeo", 0.0);
        test.history.record(&post, &saved).unwrap();
        let post_row = test
            .history
            .search(&HistoryQuery::default())
            .unwrap()
            .into_iter()
            .find(|found| found.video.video_id == "Post1")
            .unwrap()
            .id;

        let target = test.folder.path().join("Archive");
        let outcome = test
            .history
            .move_files(&[video_row, missing_row, post_row], &target)
            .unwrap();
        assert_eq!((outcome.moved, outcome.missing), (3, 1));
        assert!(outcome.failed.is_empty());
        assert!(target.join("clip.bin").exists());
        assert!(target.join("1.jpg").exists());
        assert!(
            target.join("Sub").join("2.jpg").exists(),
            "a subfolder comes along"
        );
        assert!(!first.exists());

        let found = test.history.search(&HistoryQuery::default()).unwrap();
        let clip = found.iter().find(|found| found.id == video_row).unwrap();
        assert_eq!(
            clip.last_download.file_path,
            target.join("clip.bin").display().to_string()
        );
        assert!(clip.last_download.file_exists);
        let post_download = found.iter().find(|found| found.id == post_row).unwrap();
        let files = test
            .history
            .files_of(post_download.last_download.id)
            .unwrap();
        assert!(files.iter().all(|file| file.exists), "{files:?}");
        assert_eq!(
            post_download.last_download.file_path,
            target.join("1.jpg").display().to_string()
        );
    }

    #[test]
    fn locate_files_finds_a_moved_downloads_files_and_records_where_they_are() {
        let test = TestHistory::new();
        let folder = test.folder.path().join("Torrent").join("Holiday");
        fs::create_dir_all(folder.join("photos")).unwrap();
        let notes = folder.join("notes.txt");
        let beach = folder.join("photos").join("beach.jpg");
        fs::write(&notes, b"notes").unwrap();
        fs::write(&beach, b"beach").unwrap();
        let mut saved = download("h", 1, 2);
        saved.file_path = notes.display().to_string();
        saved.files = [&notes, &beach]
            .map(|path| SavedFile {
                path: path.display().to_string(),
                size: Some(5),
            })
            .to_vec();
        saved.kind = DownloadKind::Torrent;
        test.history
            .record(&video("torrent", "Hash1", "Holiday", "", 0.0), &saved)
            .unwrap();
        let row = test
            .history
            .search(&HistoryQuery::default())
            .unwrap()
            .into_iter()
            .find(|found| found.video.video_id == "Hash1")
            .unwrap();

        // Nothing missing: nothing to find, nothing changes.
        assert_eq!(test.history.locate_files(row.id, test.folder.path()), Ok(0));

        let elsewhere = test.folder.path().join("Elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::rename(&folder, elsewhere.join("Holiday")).unwrap();
        // A folder without them is refused.
        let empty = test.folder.path().join("Empty");
        fs::create_dir_all(&empty).unwrap();
        assert_eq!(
            test.history.locate_files(row.id, &empty),
            Err(HistoryError::NotLocated {
                folder: empty.display().to_string()
            })
        );
        // The folder holding them picked (its parent): found, its paths follow.
        assert_eq!(test.history.locate_files(row.id, &elsewhere), Ok(1));
        let files = test.history.files_of(row.last_download.id).unwrap();
        assert!(files.iter().all(|file| file.exists), "{files:?}");
        assert_eq!(
            files[1].path,
            elsewhere
                .join("Holiday")
                .join("photos")
                .join("beach.jpg")
                .display()
                .to_string()
        );
        assert_eq!(
            test.history.download_path(row.last_download.id).unwrap(),
            elsewhere.join("Holiday").join("notes.txt")
        );

        // Moved again, the folder itself picked: found too.
        let again = test.folder.path().join("Again");
        fs::create_dir_all(&again).unwrap();
        fs::rename(elsewhere.join("Holiday"), again.join("Holiday")).unwrap();
        assert_eq!(
            test.history.locate_files(row.id, &again.join("Holiday")),
            Ok(1)
        );
        assert!(
            test.history
                .files_of(row.last_download.id)
                .unwrap()
                .iter()
                .all(|file| file.exists)
        );
    }

    #[test]
    fn sizes_every_file_still_there_once_as_filtered() {
        let test = TestHistory::new();
        assert_eq!(
            test.history.size(&HistoryQuery::default()).unwrap(),
            HistorySize::default()
        );
        let write = |name: &str, bytes: usize| {
            let path = test.folder.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, vec![b'x'; bytes]).unwrap();
            path.display().to_string()
        };
        // A video downloaded twice: both downloads' files count.
        let clip = video("youtube", "clip", "Clip", "x", 1.0);
        for (name, bytes, at) in [("clip.mkv", 100, 1), ("clip.opus", 20, 2)] {
            let mut saved = download("p", at, 1);
            saved.file_path = write(name, bytes);
            test.history.record(&clip, &saved).unwrap();
        }
        // Downloaded twice to one file, written in capitals the second time: it counts once.
        let song = video("soundcloud", "song", "Song", "x", 1.0);
        let song_path = write("song.mp3", 7);
        for (path, at) in [(song_path.clone(), 3), (song_path.to_uppercase(), 4)] {
            let mut saved = download("p", at, 1);
            saved.file_path = path;
            test.history.record(&song, &saved).unwrap();
        }
        // A post's six files in a folder of their own, which is listed rather than asked about file by file; the
        // last was deleted since.
        let paths: Vec<String> = (1..=6)
            .map(|number| write(&format!("posts/{number}.jpg"), number))
            .collect();
        fs::remove_file(&paths[5]).unwrap();
        let mut post = video("instagram", "post", "Post", "x", 0.0);
        post.post = Some(PostContents {
            images: 6,
            videos: 0,
            others: 0,
        });
        let mut saved = saved(&paths.iter().map(String::as_str).collect::<Vec<_>>());
        saved.kind = DownloadKind::Post;
        test.history.record(&post, &saved).unwrap();
        // A video whose file is gone.
        record_kind(&test, "gone", DownloadKind::Video, 5, true);

        assert_eq!(
            test.history.size(&HistoryQuery::default()).unwrap(),
            HistorySize {
                bytes: 100 + 20 + 7 + (1 + 2 + 3 + 4 + 5),
                total_bytes: 100 + 20 + 7 + (1 + 2 + 3 + 4 + 5) + 1 + 1,
                files: 2 + 1 + 5,
                missing: 2,
            }
        );
        let only = |query: HistoryQuery| test.history.size(&query).unwrap();
        assert_eq!(
            only(HistoryQuery {
                kind: Some(DownloadKind::Post),
                ..HistoryQuery::default()
            }),
            HistorySize {
                bytes: 15,
                total_bytes: 16,
                files: 5,
                missing: 1,
            }
        );
        assert_eq!(
            only(HistoryQuery {
                files: Some(FileState::Missing),
                ..HistoryQuery::default()
            }),
            HistorySize {
                bytes: 0,
                total_bytes: 1,
                files: 0,
                missing: 1,
            }
        );
        assert_eq!(
            only(HistoryQuery {
                search: Some("clip".to_owned()),
                ..HistoryQuery::default()
            }),
            HistorySize {
                bytes: 120,
                total_bytes: 120,
                files: 2,
                missing: 0,
            }
        );
    }

    #[test]
    fn lists_only_videos_whose_file_is_missing_or_there_page_after_page() {
        let test = TestHistory::new();
        for index in 0..5 {
            record_kind(
                &test,
                &format!("gone{index}"),
                DownloadKind::Video,
                index,
                true,
            );
            record_kind(
                &test,
                &format!("here{index}"),
                DownloadKind::Video,
                index,
                false,
            );
        }
        let query = HistoryQuery {
            files: Some(FileState::Missing),
            sort: HistorySort::Title,
            ..HistoryQuery::default()
        };
        let first = test.history.page(&query, 0, 3).unwrap();
        let second = test.history.page(&query, 3, 3).unwrap();
        assert_eq!((first.total, second.total), (5, 5));
        let paged: Vec<_> = first
            .videos
            .iter()
            .chain(&second.videos)
            .map(|video| video.video.title.as_str())
            .collect();
        assert_eq!(paged, ["gone0", "gone1", "gone2", "gone3", "gone4"]);
        assert!(paged.iter().all(|title| title.starts_with("gone")));

        // A file that comes back leaves the list from the next first page on, and one that goes joins it.
        fs::write(test.folder.path().join("gone0.bin"), b"x").unwrap();
        fs::remove_file(test.folder.path().join("here4.bin")).unwrap();
        let again = test.history.page(&query, 0, 10).unwrap();
        assert_eq!(
            titles(&again.videos),
            ["gone1", "gone2", "gone3", "gone4", "here4"]
        );
        assert_eq!(
            test.history.ids(&query).unwrap().len(),
            5,
            "ticking them all ticks those"
        );

        let present = HistoryQuery {
            files: Some(FileState::Present),
            ..query
        };
        let here = test.history.page(&present, 0, 10).unwrap();
        assert_eq!(here.total, 5);
        assert_eq!(
            titles(&here.videos),
            ["gone0", "here0", "here1", "here2", "here3"]
        );
    }

    #[test]
    fn gives_every_matching_videos_id_in_order() {
        let test = TestHistory::new();
        let a = record_kind(&test, "a", DownloadKind::Video, 1, false);
        let b = record_kind(&test, "b", DownloadKind::Audio, 2, false);
        let c = record_kind(&test, "c", DownloadKind::Video, 3, false);
        let query = HistoryQuery {
            sort: HistorySort::Downloaded,
            descending: true,
            ..HistoryQuery::default()
        };
        assert_eq!(test.history.ids(&query).unwrap(), [c, b, a]);
        let videos_only = HistoryQuery {
            kind: Some(DownloadKind::Video),
            ..query
        };
        assert_eq!(test.history.ids(&videos_only).unwrap(), [c, a]);
    }

    #[test]
    fn forgets_several_videos_at_once() {
        let test = TestHistory::new();
        let a = record_kind(&test, "a", DownloadKind::Video, 1, false);
        let b = record_kind(&test, "b", DownloadKind::Video, 2, false);
        record_kind(&test, "c", DownloadKind::Video, 3, false);

        assert_eq!(test.history.forget_all(&[a, b, 12345]).unwrap(), 2);
        assert_eq!(test.archive(), "youtube c\n");
        assert!(test.folder.path().join("a.bin").exists(), "files stay");
        assert_eq!(test.history.forget(a), Err(HistoryError::NotFound));
    }

    #[test]
    fn finds_the_files_to_show_in_their_folders() {
        let test = TestHistory::new();
        let a = record_kind(&test, "a", DownloadKind::Video, 1, false);
        let gone = record_kind(&test, "gone", DownloadKind::Video, 2, true);
        let files = test.history.latest_files(&[a, gone, 999]).unwrap();
        assert_eq!(
            files,
            [test.folder.path().join("a.bin")],
            "only files still there"
        );

        let in_folders = [
            PathBuf::from(r"C:\One\a.mkv"),
            PathBuf::from(r"C:\one\b.mkv"),
            PathBuf::from(r"C:\Two\c.mkv"),
        ];
        assert_eq!(folder_count(&in_folders), 2, "ignoring letter case");
        assert_eq!(folder_count(&[]), 0);
    }

    #[test]
    fn checks_whether_a_pages_files_are_still_there() {
        let test = TestHistory::new();
        let file = test.folder.path().join("here.mkv");
        fs::write(&file, b"video").unwrap();
        let mut here = download("p", 2, 5);
        here.file_path = file.display().to_string();
        test.history
            .record(&video("youtube", "here", "Here", "x", 1.0), &here)
            .unwrap();
        test.history
            .record(
                &video("youtube", "gone", "Gone", "x", 1.0),
                &download("p", 1, 5),
            )
            .unwrap();
        let page = test
            .history
            .page(
                &HistoryQuery {
                    sort: HistorySort::Title,
                    ..HistoryQuery::default()
                },
                0,
                10,
            )
            .unwrap();
        let exists: Vec<_> = page
            .videos
            .iter()
            .map(|video| (video.video.title.as_str(), video.last_download.file_exists))
            .collect();
        assert_eq!(exists, [("Gone", false), ("Here", true)]);
    }

    #[test]
    fn lists_a_videos_one_file() {
        let test = TestHistory::new();
        let id = test
            .history
            .record(
                &video("youtube", "a", "A", "x", 1.0),
                &download("Best Video", 1, 10),
            )
            .unwrap();
        let files = test.history.files_of(id).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].size, Some(10));
        assert!(!files[0].exists);
        assert_eq!(
            test.history
                .last_download("youtube", "a")
                .unwrap()
                .unwrap()
                .file_count,
            1
        );
    }

    #[test]
    fn finds_browser_duplicate_by_canonical_page_name_and_size() {
        let test = TestHistory::new();
        let mut pack = video("example.com", "d1", "ModPack.zip", "modder", 0.0);
        pack.url = "https://example.com/mods/123?ref=tab".to_owned();
        let mut saved = download("Direct", 100, 4096);
        saved.file_path = r"C:\does\not\exist\ModPack.zip".to_owned();
        saved.kind = DownloadKind::File;
        test.history.record(&pack, &saved).unwrap();

        // Same canonical page (different query/fragment), different case filename, same size -> match.
        let hit = test
            .history
            .find_browser_duplicate(
                "https://Example.com/mods/123?token=abc#dl",
                "modpack.zip",
                Some(4096),
            )
            .unwrap();
        assert!(hit.is_some());
        assert_eq!(hit.unwrap().downloaded_at, 100);

        // Unknown size still matches by page and name.
        assert!(
            test.history
                .find_browser_duplicate("https://example.com/mods/123", "ModPack.zip", None)
                .unwrap()
                .is_some()
        );

        // Different size -> updated upload, NOT duplicate.
        assert!(
            test.history
                .find_browser_duplicate("https://example.com/mods/123", "ModPack.zip", Some(8192))
                .unwrap()
                .is_none()
        );

        // Different page -> NOT duplicate.
        assert!(
            test.history
                .find_browser_duplicate("https://example.com/mods/999", "ModPack.zip", Some(4096))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn renames_single_and_multi_file_history_items_and_preserves_archive() {
        let test = TestHistory::new();
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("Downloads");
        let dedicated = root.join("Album");
        std::fs::create_dir_all(&dedicated).unwrap();

        // Single video file: preserves extension, allows case-only rename, refuses collisions, preserves archive.txt.
        let vid_path = root.join("clip.tar.gz");
        std::fs::write(&vid_path, b"one").unwrap();
        let collider = root.join("taken.tar.gz");
        std::fs::write(&collider, b"two").unwrap();
        let vid = video("youtube", "yt1", "Clip", "Creator", 10.0);
        let mut vid_dl = download("Best", 100, 3);
        vid_dl.file_path = vid_path.display().to_string();
        let vid_row = test.history.record(&vid, &vid_dl).unwrap();
        let vid_video_id = test
            .history
            .page(&HistoryQuery::default(), 0, 10)
            .unwrap()
            .videos
            .into_iter()
            .find(|v| v.video.video_id == "yt1")
            .unwrap()
            .id;

        assert!(matches!(
            test.history.rename_video(vid_video_id, "taken", &[]),
            Err(HistoryError::NameTaken { .. })
        ));
        let (dl_id, new_primary) = test
            .history
            .rename_video(vid_video_id, "Renamed Clip", &[])
            .unwrap();
        assert_eq!(dl_id, vid_row);
        let expected_clip = root.join("Renamed Clip.tar.gz");
        assert!(expected_clip.exists());
        assert!(!vid_path.exists());
        assert_eq!(new_primary, expected_clip.display().to_string());
        // Case-only rename works on Windows.
        let (_, case_primary) = test
            .history
            .rename_video(vid_video_id, "renamed clip", &[])
            .unwrap();
        assert_eq!(
            case_primary,
            root.join("renamed clip.tar.gz").display().to_string()
        );
        // video_id & archive.txt preserved.
        let archive = std::fs::read_to_string(&test.history.archive_path).unwrap();
        assert!(archive.contains("youtube yt1"));

        // Multi-file post in a protected root stays in root -> creates <New Name> subfolder instead of renaming root.
        let loose_a = dedicated.join("01.jpg");
        let loose_b = dedicated.join("02.jpg");
        std::fs::write(&loose_a, b"a").unwrap();
        std::fs::write(&loose_b, b"b").unwrap();
        let mut post = video("instagram", "ig1", "MyPost", "Artist", 0.0);
        post.post = Some(PostContents {
            images: 2,
            videos: 0,
            others: 0,
        });
        let mut post_dl = download("", 200, 2);
        post_dl.file_path = loose_a.display().to_string();
        post_dl.files = vec![
            SavedFile {
                path: loose_a.display().to_string(),
                size: Some(1),
            },
            SavedFile {
                path: loose_b.display().to_string(),
                size: Some(1),
            },
        ];
        post_dl.kind = DownloadKind::Post;
        let post_dl_id = test.history.record(&post, &post_dl).unwrap();
        // Passing `dedicated` as protected_root forces creating `dedicated/Set One/` instead of renaming `dedicated`.
        let moved_primary = test
            .history
            .rename_download_with_context(
                post_dl_id,
                "Set One",
                None,
                std::slice::from_ref(&dedicated),
            )
            .unwrap();
        assert!(dedicated.exists(), "protected root is preserved");
        assert!(dedicated.join("Set One").join("01.jpg").exists());
        assert!(dedicated.join("Set One").join("02.jpg").exists());
        assert_eq!(
            moved_primary,
            dedicated
                .join("Set One")
                .join("01.jpg")
                .display()
                .to_string()
        );
        // Renaming again now renames the dedicated `Set One` subfolder in place to `Set Two`.
        let in_place_primary = test
            .history
            .rename_download_with_context(
                post_dl_id,
                "Set Two",
                None,
                std::slice::from_ref(&dedicated),
            )
            .unwrap();
        assert!(!dedicated.join("Set One").exists());
        assert!(dedicated.join("Set Two").join("01.jpg").exists());
        assert_eq!(
            in_place_primary,
            dedicated
                .join("Set Two")
                .join("01.jpg")
                .display()
                .to_string()
        );
    }
    #[test]
    fn keeps_what_the_rules_matched_on_with_the_download() {
        let test = TestHistory::new();
        let mut file = VideoInfo {
            files: Some(FileContents {
                count: 1,
                bytes: 4096,
            }),
            tags: vec![VideoTag::named("cats")],
            direct: Some(crate::metadata::DirectDetails {
                from_browser: true,
                page: Some("https://example.com/".to_owned()),
                size_unknown: false,
                store_id: Some("7".to_owned()),
                ..crate::metadata::DirectDetails::default()
            }),
            ..video("example.com", "file", "File", "Someone", 0.0)
        };
        let details = RuleDetails::of(&file, None);
        assert_eq!(
            details,
            RuleDetails {
                size: Some(Some(4096)),
                page: Some(Some("https://example.com/".to_owned())),
                from_browser: Some(true),
                trackers: Some(Vec::new()),
                tags: Some(vec![VideoTag::named("cats")]),
            }
        );
        test.history
            .record(
                &file,
                &NewDownload {
                    rule_details: details.clone(),
                    ..download("", 1, 4096)
                },
            )
            .unwrap();
        file.video_id = "older".to_owned();
        test.history.record(&file, &download("", 0, 10)).unwrap();
        let downloads = newest_downloads(&test.history.database, 10).unwrap();
        assert_eq!(
            downloads[0].rule_details, details,
            "kept as the rules saw it"
        );
        assert_eq!(
            downloads[1].rule_details,
            RuleDetails::default(),
            "nothing known for one recorded without"
        );
    }

    #[test]
    fn exports_filtered_and_selected_history_as_links_txt_and_csv() {
        let test = TestHistory::new();
        let existing_file = test.folder.path().join("present.mkv");
        fs::write(&existing_file, b"video").unwrap();

        let mut clip1 = video("youtube", "a1", "Alpha, \"Clip\"\nOne", "Alice", 12.0);
        clip1.url = "https://www.youtube.com/watch?v=a1".to_owned();
        let mut dl1 = download("Best Video", 100, 1024);
        dl1.file_path = existing_file.display().to_string();
        let id1 = test.history.record(&clip1, &dl1).unwrap();

        let mut clip2 = video("instagram", "b2", "Beta Post", "Bob", 0.0);
        clip2.url = "https://www.instagram.com/p/b2/".to_owned();
        clip2.site_name = "instagram.com".to_owned();
        let mut dl2 = download("", 200, 2048);
        dl2.kind = DownloadKind::Post;
        dl2.file_path = test.folder.path().join("missing.jpg").display().to_string();
        let id2 = test.history.record(&clip2, &dl2).unwrap();

        let mut browser_file = video("example", "c3", "Archive", "Carol", 0.0);
        browser_file.url = "https://example.com/archive.zip".to_owned();
        browser_file.site_name = "example.com".to_owned();
        let mut dl3 = download("", 300, 4096);
        dl3.kind = DownloadKind::File;
        dl3.rule_details.from_browser = Some(true);
        let id3 = test.history.record(&browser_file, &dl3).unwrap();

        let mut torrent_dl = video("torrent", "d4", "Linux ISO", "", 0.0);
        torrent_dl.uploader = None;
        torrent_dl.site_name = "Torrent".to_owned();
        torrent_dl.url = "magnet:?xt=urn:btih:d4".to_owned();
        let mut dl4 = download("", 400, 8192);
        dl4.kind = DownloadKind::Torrent;
        let _id4 = test.history.record(&torrent_dl, &dl4).unwrap();

        // Filtered query (downloaded DESC): torrent -> browser -> instagram -> youtube.
        let desc_query = HistoryQuery {
            descending: true,
            ..HistoryQuery::default()
        };
        let links = test.history.export_links(&desc_query, None).unwrap();
        assert_eq!(
            links,
            [
                "magnet:?xt=urn:btih:d4",
                "https://example.com/archive.zip",
                "https://www.instagram.com/p/b2/",
                "https://www.youtube.com/watch?v=a1",
            ]
        );

        // Filtered query narrowed by site.
        let filtered = HistoryQuery {
            site: Some("instagram".to_owned()),
            ..HistoryQuery::default()
        };
        assert_eq!(
            test.history.export_links(&filtered, None).unwrap(),
            ["https://www.instagram.com/p/b2/"]
        );

        // Selected IDs keep query sort order (ascending downloaded_at -> id1 then id3).
        let asc_query = HistoryQuery {
            descending: false,
            ..HistoryQuery::default()
        };
        assert_eq!(
            test.history
                .export_links(&asc_query, Some(&[id3, id1]))
                .unwrap(),
            [
                "https://www.youtube.com/watch?v=a1",
                "https://example.com/archive.zip",
            ]
        );
        assert!(
            test.history
                .export_links(&HistoryQuery::default(), Some(&[]))
                .unwrap()
                .is_empty()
        );

        // Duplicate URLs collapse cleanly in TXT output (keeping descending query order).
        let mut rows = test
            .history
            .export_rows(&desc_query, Some(&[id1, id2]))
            .unwrap();
        rows.push(rows[0].clone());
        let (txt, txt_count) = format_export_txt(&rows);
        assert_eq!(txt_count, 2);
        assert_eq!(
            txt,
            "https://www.instagram.com/p/b2/\nhttps://www.youtube.com/watch?v=a1\n"
        );

        // CSV output starts with UTF-8 BOM, escapes quotes/commas/newlines, maps Origin/Kind/On Disk cleanly,
        // and writes atomically to disk.
        let csv_path = test.folder.path().join("export.csv");
        let count = test
            .history
            .export_to_file(&asc_query, None, HistoryExportFormat::Csv, &csv_path)
            .unwrap();
        assert_eq!(count, 4);
        let written = fs::read_to_string(&csv_path).unwrap();
        assert!(written.starts_with("\u{FEFF}Title,Uploader,Site,Origin,Kind,Preset,URL,Downloaded At,File Size (Bytes),On Disk,File Path\r\n"));
        assert!(written.contains(&format!(
            "\"Alpha, \"\"Clip\"\"\nOne\",Alice,youtube.com,Video Site,Video,Best Video,https://www.youtube.com/watch?v=a1,1970-01-01T00:01:40Z,1024,Yes,{}\r\n",
            existing_file.display()
        )));
        assert!(written.contains("Beta Post,Bob,instagram.com,Post,Post,,https://www.instagram.com/p/b2/,1970-01-01T00:03:20Z,2048,No,"));
        assert!(written.contains("Archive,Carol,example.com,Browser,File,,https://example.com/archive.zip,1970-01-01T00:05:00Z,4096,No,"));
        assert!(written.contains("Linux ISO,,Torrent,Torrent,Torrent,,magnet:?xt=urn:btih:d4,1970-01-01T00:06:40Z,8192,No,"));
    }

    #[test]
    fn open_target_selects_primary_executable_or_folder_without_changing_download_path() {
        let test = TestHistory::new();
        let unpacked = test.folder.path().join("MyTool Release");
        fs::create_dir_all(&unpacked).unwrap();
        let ico = unpacked.join("app.ico");
        let readme = unpacked.join("README.txt");
        let uninst = unpacked.join("uninstall.exe");
        let exe = unpacked.join("MyTool.exe");
        for (path, bytes) in [
            (&ico, b"ico".as_slice()),
            (&readme, b"readme"),
            (&uninst, b"uninstaller"),
            (&exe, b"main-binary"),
        ] {
            fs::write(path, bytes).unwrap();
        }
        let info = video("github.com", "r1", "MyTool v1.0", "Author", 0.0);
        let dl_id = test
            .history
            .record(
                &info,
                &NewDownload {
                    preset: String::new(),
                    file_path: ico.display().to_string(),
                    files: vec![
                        SavedFile {
                            path: ico.display().to_string(),
                            size: Some(3),
                        },
                        SavedFile {
                            path: readme.display().to_string(),
                            size: Some(6),
                        },
                        SavedFile {
                            path: uninst.display().to_string(),
                            size: Some(11),
                        },
                        SavedFile {
                            path: exe.display().to_string(),
                            size: Some(11),
                        },
                    ],
                    file_size: Some(31),
                    format: None,
                    downloaded_at: 500,
                    origin: HistoryOrigin::Tsundoku,
                    kind: DownloadKind::File,
                    share_paths: Vec::new(),
                    rule_details: RuleDetails::default(),
                },
            )
            .unwrap();
        assert_eq!(test.history.download_path(dl_id).unwrap(), ico);
        assert_eq!(test.history.open_target(dl_id).unwrap(), exe);

        // Ambiguous multiple top-level executables fall back to the extracted folder.
        let ambig_dir = test.folder.path().join("Suite");
        fs::create_dir_all(&ambig_dir).unwrap();
        let a_exe = ambig_dir.join("Alpha.exe");
        let b_exe = ambig_dir.join("Beta.exe");
        fs::write(&a_exe, b"a").unwrap();
        fs::write(&b_exe, b"b").unwrap();
        let ambig_id = test
            .history
            .record(
                &video("github.com", "r2", "Suite", "Author", 0.0),
                &NewDownload {
                    preset: String::new(),
                    file_path: a_exe.display().to_string(),
                    files: vec![
                        SavedFile {
                            path: a_exe.display().to_string(),
                            size: Some(1),
                        },
                        SavedFile {
                            path: b_exe.display().to_string(),
                            size: Some(1),
                        },
                    ],
                    file_size: Some(2),
                    format: None,
                    downloaded_at: 600,
                    origin: HistoryOrigin::Tsundoku,
                    kind: DownloadKind::File,
                    share_paths: Vec::new(),
                    rule_details: RuleDetails::default(),
                },
            )
            .unwrap();
        assert_eq!(test.history.open_target(ambig_id).unwrap(), ambig_dir);
    }

    #[test]
    fn sanitizes_site_grouping_sorting_and_filtering_preserving_dedup() {
        let test = TestHistory::new();
        let record_raw =
            |site: &str, site_name: &str, id: &str, url: &str, title: &str, at: i64| {
                let mut v = video(site, id, title, "Creator", 10.0);
                v.site_name = site_name.to_owned();
                v.url = url.to_owned();
                test.history.record(&v, &download("p", at, 1)).unwrap();
            };

        // Pixiv variants collapse under ("pixiv.net", "pixiv") while preserving raw dedup keys.
        record_raw(
            "pixiv",
            "pixiv.net",
            "p1",
            "https://www.pixiv.net/artworks/1",
            "Pixiv 1",
            10,
        );
        record_raw(
            "pixiv",
            "www.pixiv.net",
            "p2",
            "https://www.pixiv.net/artworks/2",
            "Pixiv 2",
            20,
        );
        record_raw(
            "pixiv_embed",
            "embed.pixiv.net",
            "p3",
            "https://embed.pixiv.net/3",
            "Pixiv 3",
            30,
        );
        record_raw(
            "i.pximg.net",
            "i.pximg.net",
            "p4",
            "https://i.pximg.net/img/4.jpg",
            "Pixiv 4",
            40,
        );

        // YouTube and X CDN/short-domain variants collapse cleanly too.
        record_raw(
            "youtube",
            "YouTube",
            "y1",
            "https://www.youtube.com/watch?v=y1",
            "YT 1",
            50,
        );
        record_raw(
            "youtu.be",
            "youtu.be",
            "y2",
            "https://youtu.be/y2",
            "YT 2",
            60,
        );
        record_raw(
            "twitter",
            "twitter.com",
            "x1",
            "https://twitter.com/u/status/1",
            "X 1",
            70,
        );
        record_raw(
            "pbs.twimg.com",
            "pbs.twimg.com",
            "x2",
            "https://pbs.twimg.com/media/2.jpg",
            "X 2",
            80,
        );

        // Multi-part TLDs collapse subdomains to registrable domain and display bare stem when unique.
        record_raw(
            "bbc",
            "news.bbc.co.uk",
            "b1",
            "https://news.bbc.co.uk/1",
            "BBC 1",
            90,
        );
        record_raw(
            "bbc_www",
            "www.bbc.co.uk",
            "b2",
            "https://www.bbc.co.uk/2",
            "BBC 2",
            100,
        );
        record_raw(
            "shop",
            "shop.kantan.co.jp",
            "j1",
            "https://shop.kantan.co.jp/1",
            "Japan 1",
            110,
        );

        let filters = test.history.filters().unwrap();
        let sites: Vec<_> = filters
            .sites
            .iter()
            .map(|s| (s.site.as_str(), s.site_name.as_str()))
            .collect();
        assert_eq!(
            sites,
            [
                ("bbc.co.uk", "bbc"),
                ("kantan.co.jp", "kantan"),
                ("pixiv.net", "pixiv"),
                ("x.com", "x"),
                ("youtube.com", "youtube"),
            ]
        );

        let by_site = grouped(&test, HistoryGroup::Site, HistorySort::Downloaded, true);
        assert_eq!(
            by_site.groups,
            [
                group(Some("bbc.co.uk"), Some("bbc"), 2),
                group(Some("kantan.co.jp"), Some("kantan"), 1),
                group(Some("pixiv.net"), Some("pixiv"), 4),
                group(Some("x.com"), Some("x"), 2),
                group(Some("youtube.com"), Some("youtube"), 2),
            ]
        );
        assert_eq!(
            by_site.titles,
            [
                "BBC 2", "BBC 1", "Japan 1", "Pixiv 4", "Pixiv 3", "Pixiv 2", "Pixiv 1", "X 2",
                "X 1", "YT 2", "YT 1"
            ]
        );

        // Filtering by canonical site matches all underlying subdomains/aliases.
        let pixiv_only = test
            .history
            .search(&HistoryQuery {
                site: Some("pixiv.net".to_owned()),
                sort: HistorySort::Title,
                ..HistoryQuery::default()
            })
            .unwrap();
        assert_eq!(
            titles(&pixiv_only),
            ["Pixiv 1", "Pixiv 2", "Pixiv 3", "Pixiv 4"]
        );

        // Raw dedup keys and archive.txt remain untouched.
        assert!(test.history.last_download("pixiv", "p1").unwrap().is_some());
        assert!(
            test.history
                .last_download("pixiv.net", "p1")
                .unwrap()
                .is_none()
        );
        let archive = test.archive();
        assert!(archive.contains("pixiv p1\n"), "{archive}");
        assert!(archive.contains("youtube y1\n"), "{archive}");
    }

    #[test]
    fn site_display_falls_back_to_domain_on_tld_collision_and_sorts_by_label() {
        let test = TestHistory::new();
        let record_raw = |site: &str, site_name: &str, id: &str, at: i64| {
            let mut v = video(site, id, id, "u", 5.0);
            v.site_name = site_name.to_owned();
            v.url = format!("https://{site_name}/{id}");
            test.history.record(&v, &download("p", at, 1)).unwrap()
        };

        // `example.com` and `example.org` share stem `example`, and `example-bar.net` checks label vs raw order.
        record_raw("ex_com", "sub.example.com", "com1", 10);
        record_raw("ex_org", "example.org", "org1", 20);
        record_raw("ex_bar", "example-bar.net", "bar1", 30);

        // Displayed labels collide for `example.*` -> `"example.com"`, `"example.org"`; `"example-bar"` stays bare.
        // Sort order puts "example-bar" before "example.com" (`'-' < '.'`).
        let filters = test.history.filters().unwrap();
        let sites: Vec<_> = filters
            .sites
            .iter()
            .map(|s| (s.site.as_str(), s.site_name.as_str()))
            .collect();
        assert_eq!(
            sites,
            [
                ("example-bar.net", "example-bar"),
                ("example.com", "example.com"),
                ("example.org", "example.org"),
            ]
        );

        let sorted = test
            .history
            .search(&HistoryQuery {
                sort: HistorySort::Site,
                descending: false,
                ..HistoryQuery::default()
            })
            .unwrap();
        assert_eq!(titles(&sorted), ["bar1", "com1", "org1"]);

        // Filtering by `example.com` excludes `example.org`.
        let filtered = test
            .history
            .search(&HistoryQuery {
                site: Some("example.com".to_owned()),
                ..HistoryQuery::default()
            })
            .unwrap();
        assert_eq!(titles(&filtered), ["com1"]);

        // Once `example.org` is forgotten, `example.com` reverts cleanly to bare `"example"`.
        let org_video_id = sorted
            .iter()
            .find(|v| v.video.video_id == "org1")
            .unwrap()
            .id;
        test.history.forget(org_video_id).unwrap();

        let after_filters = test.history.filters().unwrap();
        let after_sites: Vec<_> = after_filters
            .sites
            .iter()
            .map(|s| (s.site.as_str(), s.site_name.as_str()))
            .collect();
        assert_eq!(
            after_sites,
            [
                ("example.com", "example"),
                ("example-bar.net", "example-bar"),
            ]
        );
        let after_sorted = test
            .history
            .search(&HistoryQuery {
                sort: HistorySort::Site,
                descending: false,
                ..HistoryQuery::default()
            })
            .unwrap();
        assert_eq!(titles(&after_sorted), ["com1", "bar1"]);
    }

    #[test]
    fn backfills_canonical_sites_for_pre_migration_videos() {
        let folder = tempfile::tempdir().unwrap();
        let database = Arc::new(Database::open_in_memory().unwrap());
        {
            let connection = database.lock();
            connection
                .execute(
                    "INSERT INTO videos (site, site_name, video_id, url, title, first_downloaded_at)
                     VALUES ('twitter', 'pbs.twimg.com', 'legacy1', 'https://pbs.twimg.com/a.jpg', 'Legacy Tweet Media', 100)",
                    [],
                )
                .unwrap();
            let vid = connection.last_insert_rowid();
            connection
                .execute(
                    "INSERT INTO downloads (video, preset, file_path, downloaded_at)
                     VALUES (?1, '', 'D:\\a.jpg', 100)",
                    [vid],
                )
                .unwrap();
        }
        let history =
            History::new(Arc::clone(&database), folder.path().join("archive.txt")).unwrap();
        let filters = history.filters().unwrap();
        assert_eq!(
            filters.sites,
            vec![HistorySite {
                site: "x.com".to_owned(),
                site_name: "x".to_owned(),
            }]
        );
    }

    #[test]
    fn size_reports_dual_totals_with_recorded_sizes_for_missing_files_and_deduplicates_paths() {
        let test = TestHistory::new();
        let present_path = test.folder.path().join("present.bin");
        fs::write(&present_path, vec![b'a'; 150]).unwrap();
        let deleted_path = test.folder.path().join("deleted.bin");
        fs::write(&deleted_path, vec![b'b'; 300]).unwrap();
        fs::remove_file(&deleted_path).unwrap();

        let first = video("youtube", "v1", "Present", "x", 1.0);
        let mut first_dl = download("p", 1, 150);
        first_dl.file_path = present_path.display().to_string();
        test.history.record(&first, &first_dl).unwrap();

        // Re-downloaded deleted path twice with mixed casing: counted once using max recorded size (300).
        let second = video("youtube", "v2", "Deleted", "x", 1.0);
        let mut second_dl_a = download("p", 2, 200);
        second_dl_a.file_path = deleted_path.display().to_string();
        test.history.record(&second, &second_dl_a).unwrap();
        let mut second_dl_b = download("p", 3, 300);
        second_dl_b.file_path = deleted_path.display().to_string().to_uppercase();
        test.history.record(&second, &second_dl_b).unwrap();

        assert_eq!(
            test.history.size(&HistoryQuery::default()).unwrap(),
            HistorySize {
                bytes: 150,
                total_bytes: 450,
                files: 1,
                missing: 1,
            }
        );

        let all_missing_only = test
            .history
            .size(&HistoryQuery {
                files: Some(FileState::Missing),
                ..HistoryQuery::default()
            })
            .unwrap();
        assert_eq!(
            all_missing_only,
            HistorySize {
                bytes: 0,
                total_bytes: 300,
                files: 0,
                missing: 1,
            }
        );
    }

    #[test]
    fn insights_groups_by_sanitized_site_and_folder_and_supports_folder_filtering() {
        let test = TestHistory::new();
        let yt_dir = test.folder.path().join("YouTube");
        let posts_dir = test.folder.path().join("Posts");
        fs::create_dir_all(&yt_dir).unwrap();
        fs::create_dir_all(&posts_dir).unwrap();

        let yt_here = yt_dir.join("clip.mp4");
        fs::write(&yt_here, vec![b'x'; 250]).unwrap();
        let yt_gone = yt_dir.join("gone.mp4");

        let post_a = posts_dir.join("1.jpg");
        let post_b = posts_dir.join("2.jpg");
        fs::write(&post_a, vec![b'p'; 100]).unwrap();
        fs::write(&post_b, vec![b'p'; 80]).unwrap();

        let v1 = video("youtube", "y1", "Clip", "x", 1.0);
        let mut d1 = download("p", 1, 250);
        d1.file_path = yt_here.display().to_string();
        test.history.record(&v1, &d1).unwrap();

        let v2 = video("youtube", "y2", "Gone", "x", 1.0);
        let mut d2 = download("p", 2, 500);
        d2.file_path = yt_gone.display().to_string();
        test.history.record(&v2, &d2).unwrap();

        let mut v3 = video("twitter", "tw1", "Post", "y", 0.0);
        v3.site_name = "pbs.twimg.com".to_owned();
        v3.url = "https://pbs.twimg.com/tw1.jpg".to_owned();
        v3.post = Some(PostContents {
            images: 2,
            videos: 0,
            others: 0,
        });
        let d3 = NewDownload {
            file_path: post_a.display().to_string(),
            files: vec![
                SavedFile {
                    path: post_a.display().to_string(),
                    size: Some(100),
                },
                SavedFile {
                    path: post_b.display().to_string(),
                    size: Some(80),
                },
            ],
            kind: DownloadKind::Post,
            ..download("p", 3, 180)
        };
        test.history.record(&v3, &d3).unwrap();

        let insights = test.history.insights(&HistoryQuery::default()).unwrap();
        assert_eq!(insights.by_site.len(), 2);
        assert_eq!(
            insights.by_site[0],
            HistoryStorageEntry {
                key: "youtube.com".to_owned(),
                label: "youtube".to_owned(),
                on_disk_bytes: 250,
                total_bytes: 750,
                files: 1,
                missing: 1,
                items: 2,
            }
        );
        assert_eq!(
            insights.by_site[1],
            HistoryStorageEntry {
                key: "x.com".to_owned(),
                label: "x".to_owned(),
                on_disk_bytes: 180,
                total_bytes: 180,
                files: 2,
                missing: 0,
                items: 1,
            }
        );

        assert_eq!(insights.by_folder.len(), 2);
        assert_eq!(insights.by_folder[0].label, yt_dir.display().to_string());
        assert_eq!(insights.by_folder[0].on_disk_bytes, 250);
        assert_eq!(insights.by_folder[0].total_bytes, 750);
        assert_eq!(insights.by_folder[1].label, posts_dir.display().to_string());
        assert_eq!(insights.by_folder[1].on_disk_bytes, 180);

        // Scoping insights to a folder filter returns only that folder's data.
        let folder_filtered = HistoryQuery {
            folder: Some(format!("{}\\", posts_dir.display())),
            ..HistoryQuery::default()
        };
        let rows = test.history.search(&folder_filtered).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].video.video_id, "tw1");

        let scoped_insights = test.history.insights(&folder_filtered).unwrap();
        assert_eq!(scoped_insights.by_site.len(), 1);
        assert_eq!(scoped_insights.by_site[0].key, "x.com");
        assert_eq!(scoped_insights.by_folder.len(), 1);
        assert_eq!(scoped_insights.by_folder[0].items, 1);
    }

    #[test]
    fn filters_and_exports_history_by_origin() {
        let test = TestHistory::new();
        let file_a = test.folder.path().join("tsundoku.mp4");
        let file_b = test.folder.path().join("browser.zip");
        let file_c = test.folder.path().join("torrent.iso");
        fs::write(&file_a, vec![1u8; 100]).unwrap();
        fs::write(&file_b, vec![2u8; 200]).unwrap();
        fs::write(&file_c, vec![3u8; 300]).unwrap();

        let mut tsundoku_dl = download("Best Video", 10, 100);
        tsundoku_dl.file_path = file_a.display().to_string();
        tsundoku_dl.origin = HistoryOrigin::Tsundoku;
        test.history
            .record(&video("youtube", "y1", "Normal", "u1", 10.0), &tsundoku_dl)
            .unwrap();

        let mut browser_dl = download("", 20, 200);
        browser_dl.kind = DownloadKind::File;
        browser_dl.origin = HistoryOrigin::Browser;
        browser_dl.file_path = file_b.display().to_string();
        test.history
            .record(
                &video("example.com", "b1", "BrowserZip", "u2", 0.0),
                &browser_dl,
            )
            .unwrap();

        let mut torrent_dl = download("", 30, 300);
        torrent_dl.kind = DownloadKind::Torrent;
        torrent_dl.origin = HistoryOrigin::Torrent;
        torrent_dl.file_path = file_c.display().to_string();
        test.history
            .record(&video("torrent", "t1", "LinuxISO", "", 0.0), &torrent_dl)
            .unwrap();

        let check_origin = |origin: Option<HistoryOrigin>, expected: &[&str]| {
            let query = HistoryQuery {
                origin,
                ..HistoryQuery::default()
            };
            let found = test.history.search(&query).unwrap();
            assert_eq!(titles(&found), expected);
        };

        check_origin(None, &["Normal", "BrowserZip", "LinuxISO"]);
        check_origin(Some(HistoryOrigin::Tsundoku), &["Normal"]);
        check_origin(Some(HistoryOrigin::Browser), &["BrowserZip"]);
        check_origin(Some(HistoryOrigin::Torrent), &["LinuxISO"]);

        let browser_query = HistoryQuery {
            origin: Some(HistoryOrigin::Browser),
            ..HistoryQuery::default()
        };
        assert_eq!(test.history.size(&browser_query).unwrap().total_bytes, 200);
        assert_eq!(
            test.history
                .groups(&HistoryQuery {
                    group: HistoryGroup::Site,
                    ..browser_query.clone()
                })
                .unwrap()
                .len(),
            1
        );
        let exported = test.history.export_rows(&browser_query, None).unwrap();
        assert_eq!(exported.len(), 1);
        assert_eq!(exported[0].origin, "Browser");
        assert_eq!(exported[0].title, "BrowserZip");
    }

    #[test]
    fn records_aliases_dedupes_sanitizes_matches_duplicates_and_cascades_forget() {
        let test = TestHistory::new();
        let mut primary = video("mediafire", "mf123", "ArchivePack_v1.7z", "Uploader", 0.0);
        primary.url = "https://www.mediafire.com/file/mf123/ArchivePack_v1.7z/file".to_owned();
        primary.files = Some(crate::metadata::FileContents {
            count: 1,
            bytes: 8192,
        });
        primary.checksum = Some("ABCDEF0123456789".to_owned());

        let aliases = vec![
            crate::mirrors::MirrorEntry {
                url: "https://user:pass@mega.nz/file/MEGA1?password=secret#KeyOne".to_owned(),
                host_name: "mega.nz".to_owned(),
                status: crate::mirrors::MirrorStatus::Untried,
                kind: crate::mirrors::MirrorKind::Mirror,
                error_kind: None,
                site: Some("mega".to_owned()),
                video_id: Some("MEGA1".to_owned()),
                checksum: Some("abcdef0123456789".to_owned()),
            },
            crate::mirrors::MirrorEntry {
                url: "https://multiup.io/en/mirror/abc123?token=leak".to_owned(),
                host_name: "MultiUp".to_owned(),
                status: crate::mirrors::MirrorStatus::Untried,
                kind: crate::mirrors::MirrorKind::Aggregator,
                error_kind: None,
                site: None,
                video_id: None,
                checksum: None,
            },
            // Duplicate of MEGA1 with volatile query param: must deduplicate.
            crate::mirrors::MirrorEntry {
                url: "https://www.mega.nz/file/MEGA1?utm_source=test#KeyOne".to_owned(),
                host_name: "mega.nz".to_owned(),
                status: crate::mirrors::MirrorStatus::Untried,
                kind: crate::mirrors::MirrorKind::Mirror,
                error_kind: None,
                site: Some("mega".to_owned()),
                video_id: Some("MEGA1".to_owned()),
                checksum: None,
            },
        ];

        let mut dl = download("", 100, 8192);
        dl.kind = DownloadKind::File;
        test.history
            .record_opened_with_aliases(&primary, &dl, None, &aliases)
            .unwrap();

        let page = test.history.page(&HistoryQuery::default(), 0, 20).unwrap();
        assert_eq!(page.videos.len(), 1);
        let stored_video = &page.videos[0];
        assert_eq!(
            stored_video.aliases.len(),
            2,
            "primary and duplicate excluded"
        );
        assert!(
            stored_video
                .aliases
                .iter()
                .all(|alias| !alias.url.contains("user:pass")
                    && !alias.url.contains("password=secret")
                    && !alias.url.contains("token=leak")),
            "credentials and sensitive params must not appear in History aliases: {:?}",
            stored_video.aliases
        );

        // (a) Alias canonical URL match.
        let mut via_url = video("gofile", "other", "DifferentName.7z", "Uploader", 0.0);
        via_url.url = "https://mega.nz/file/MEGA1".to_owned();
        assert!(
            test.history
                .last_download_for_video(&via_url, &[])
                .unwrap()
                .is_some()
        );

        // (b) Alias (site, video_id) match.
        let mut via_site_id = video("mega", "MEGA1", "Renamed.7z", "Uploader", 0.0);
        via_site_id.url = "https://example.invalid/x".to_owned();
        assert!(
            test.history
                .last_download_for_video(&via_site_id, &[])
                .unwrap()
                .is_some()
        );

        // (c) Checksum match.
        let mut via_checksum = video("onedrive", "od9", "Other.7z", "Uploader", 0.0);
        via_checksum.url = "https://1drv.ms/u/s!other".to_owned();
        via_checksum.checksum = Some("abcdef0123456789".to_owned());
        via_checksum.files = Some(crate::metadata::FileContents {
            count: 1,
            bytes: 8192,
        });
        assert!(
            test.history
                .last_download_for_video(&via_checksum, &[])
                .unwrap()
                .is_some()
        );

        // (d) Cross-host exact safe_name + exact non-zero byte size match.
        let mut via_cross_host = video("pixeldrain", "pd42", "archivepack_v1.7z", "Uploader", 0.0);
        via_cross_host.url = "https://pixeldrain.com/u/pd42".to_owned();
        via_cross_host.files = Some(crate::metadata::FileContents {
            count: 1,
            bytes: 8192,
        });
        assert!(
            test.history
                .last_download_for_video(&via_cross_host, &[])
                .unwrap()
                .is_some()
        );

        // Size mismatch veto: same filename on different host with different byte size must NOT match.
        let mut mismatched_size = via_cross_host.clone();
        mismatched_size.files = Some(crate::metadata::FileContents {
            count: 1,
            bytes: 4096,
        });
        assert!(
            test.history
                .last_download_for_video(&mismatched_size, &[])
                .unwrap()
                .is_none()
        );

        // Browser duplicate matches cross-host filename + exact size AND saved alias URL,
        // while same-host different page stays non-duplicate.
        assert!(
            test.history
                .find_browser_duplicate(
                    "https://pixeldrain.com/u/pd99",
                    "ArchivePack_v1.7z",
                    Some(8192),
                )
                .unwrap()
                .is_some()
        );
        assert!(
            test.history
                .find_browser_duplicate("https://mega.nz/file/MEGA1", "Renamed.7z", Some(8192),)
                .unwrap()
                .is_some()
        );
        assert!(
            test.history
                .find_browser_duplicate(
                    "https://www.mediafire.com/file/different/other",
                    "ArchivePack_v1.7z",
                    Some(8192),
                )
                .unwrap()
                .is_none()
        );

        // Forget cascades and deletes all download_aliases rows.
        test.history.forget(stored_video.id).unwrap();
        let remaining: i64 = test
            .history
            .database
            .lock()
            .query_row("SELECT COUNT(*) FROM download_aliases", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(remaining, 0);
    }

    #[test]
    fn batched_pending_duplicate_lookup_matches_single_lookups_and_picks_newest() {
        let test = TestHistory::new();

        let empty_video = video("youtube", "empty1", "Nothing", "Uploader", 10.0);
        let empty_batch = test
            .history
            .last_downloads_for_pending(&[
                None,
                Some(PendingDuplicateCheck {
                    video: &empty_video,
                    mirrors: &[],
                    direct_file_name: None,
                    direct_expected_size: None,
                }),
            ])
            .unwrap();
        assert_eq!(empty_batch, vec![None, None]);

        // Record an older video that carries (mega, SHARED1) as an alias, and a newer video whose primary row is
        // (mega, SHARED1). Looking up a wrapper video with mirror (mega, SHARED1) must pick the newer download.
        let mut older = video("mediafire", "mf-old", "OlderPack.7z", "Uploader", 0.0);
        older.url = "https://www.mediafire.com/file/mf-old/OlderPack.7z/file".to_owned();
        older.files = Some(crate::metadata::FileContents {
            count: 1,
            bytes: 4096,
        });
        let older_aliases = vec![crate::mirrors::MirrorEntry {
            url: "https://mega.nz/file/SHARED1#key".to_owned(),
            host_name: "mega.nz".to_owned(),
            status: crate::mirrors::MirrorStatus::Untried,
            kind: crate::mirrors::MirrorKind::Mirror,
            error_kind: None,
            site: Some("mega".to_owned()),
            video_id: Some("SHARED1".to_owned()),
            checksum: Some("deadbeef00001111".to_owned()),
        }];
        let mut old_dl = download("", 100, 4096);
        old_dl.kind = DownloadKind::File;
        let old_id = test
            .history
            .record_opened_with_aliases(&older, &old_dl, None, &older_aliases)
            .unwrap();

        let mut newer = video("mega", "SHARED1", "NewerPack.7z", "Uploader", 0.0);
        newer.url = "https://mega.nz/file/SHARED1#key".to_owned();
        newer.files = Some(crate::metadata::FileContents {
            count: 1,
            bytes: 4096,
        });
        let mut new_dl = download("", 200, 4096);
        new_dl.kind = DownloadKind::File;
        let new_id = test
            .history
            .record_opened_with_aliases(&newer, &new_dl, None, &[])
            .unwrap();

        // Record a direct file for browser-duplicate fallback check.
        let mut direct_source = video("gofile", "gf-direct", "DirectAsset.zip", "Uploader", 0.0);
        direct_source.url = "https://gofile.io/d/gf-direct".to_owned();
        let mut direct_dl = download("", 150, 2048);
        direct_dl.kind = DownloadKind::File;
        let direct_id = test
            .history
            .record_opened_with_aliases(&direct_source, &direct_dl, None, &[])
            .unwrap();

        // 1. Primary (site, video_id)
        let primary_query = newer.clone();
        // 2. Mirror (site, video_id) matching both older alias and newer primary video row -> newer wins
        let mut mirror_both = video("pixeldrain", "pd-wrap", "Wrap.7z", "Uploader", 0.0);
        mirror_both.url = "https://pixeldrain.com/u/pd-wrap".to_owned();
        let mirror_both_entries = vec![crate::mirrors::MirrorEntry {
            url: "https://example.invalid/unknown".to_owned(),
            host_name: "mega.nz".to_owned(),
            status: crate::mirrors::MirrorStatus::Untried,
            kind: crate::mirrors::MirrorKind::Mirror,
            error_kind: None,
            site: Some("mega".to_owned()),
            video_id: Some("SHARED1".to_owned()),
            checksum: None,
        }];
        // 3. Canonical URL alias match
        let mut canon_query = video("pixeldrain", "pd-canon", "Other.7z", "Uploader", 0.0);
        canon_query.url = "https://www.mega.nz/file/SHARED1?utm_source=x#key".to_owned();
        // 4. Raw URL match
        let mut raw_url_query = video("other", "other-id", "Unrelated.7z", "Uploader", 0.0);
        raw_url_query.url = older.url.clone();
        // 5. Checksum match (size ok) and checksum veto (size mismatch)
        let mut checksum_ok = video("onedrive", "od-ok", "Diff.7z", "Uploader", 0.0);
        checksum_ok.url = "https://1drv.ms/u/s!ok".to_owned();
        checksum_ok.checksum = Some("DEADBEEF00001111".to_owned());
        checksum_ok.files = Some(crate::metadata::FileContents {
            count: 1,
            bytes: 4096,
        });
        let mut checksum_veto = checksum_ok.clone();
        checksum_veto.video_id = "od-veto".to_owned();
        checksum_veto.files = Some(crate::metadata::FileContents {
            count: 1,
            bytes: 9999,
        });
        // 6. Direct browser duplicate fallback
        let mut direct_fallback = video("direct", "dir-miss", "OtherName", "Uploader", 0.0);
        direct_fallback.url = "https://gofile.io/d/gf-direct".to_owned();

        let checks = vec![
            None,
            Some(PendingDuplicateCheck {
                video: &primary_query,
                mirrors: &[],
                direct_file_name: None,
                direct_expected_size: None,
            }),
            Some(PendingDuplicateCheck {
                video: &mirror_both,
                mirrors: &mirror_both_entries,
                direct_file_name: None,
                direct_expected_size: None,
            }),
            Some(PendingDuplicateCheck {
                video: &canon_query,
                mirrors: &[],
                direct_file_name: None,
                direct_expected_size: None,
            }),
            Some(PendingDuplicateCheck {
                video: &raw_url_query,
                mirrors: &[],
                direct_file_name: None,
                direct_expected_size: None,
            }),
            Some(PendingDuplicateCheck {
                video: &checksum_ok,
                mirrors: &[],
                direct_file_name: None,
                direct_expected_size: None,
            }),
            Some(PendingDuplicateCheck {
                video: &checksum_veto,
                mirrors: &[],
                direct_file_name: None,
                direct_expected_size: None,
            }),
            Some(PendingDuplicateCheck {
                video: &direct_fallback,
                mirrors: &[],
                direct_file_name: Some("DirectAsset.zip"),
                direct_expected_size: Some(2048),
            }),
        ];
        let results = test.history.last_downloads_for_pending(&checks).unwrap();
        let ids: Vec<Option<i64>> = results
            .iter()
            .map(|entry| entry.as_ref().map(|dl| dl.id))
            .collect();
        assert_eq!(
            ids,
            vec![
                None,
                Some(new_id),
                Some(new_id),
                Some(old_id),
                Some(old_id),
                Some(old_id),
                None,
                Some(direct_id),
            ]
        );
        assert_eq!(
            test.history
                .last_download_for_video(&mirror_both, &mirror_both_entries)
                .unwrap()
                .map(|dl| dl.id),
            Some(new_id)
        );
    }
}
