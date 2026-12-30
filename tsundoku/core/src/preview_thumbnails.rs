//! Preview thumbnails kept in the data folder's `preview-thumbnails\`, for Pending links, saved Pending profile
//! listings, and queued downloads (TSUN-022, TSUN-074): each link's primary thumbnail (and locked Fanbox post cover /
//! Pending listing avatar) is downloaded and kept on disk as soon as it's read; pre-fetched Pending profiles also
//! queue up to `PREFETCH_THUMBNAIL_CAP` initial item thumbnails gently at low priority; and Pending picker items,
//! extra pages, and multi-image `postFiles` thumbnails are saved on disk lazily when first viewed. Pictures preserve
//! their original aspect ratio for Masonry tiles (scaled down only when larger than `MAX_EDGE` and `RAW_KEEP_LIMIT`),
//! handle Pixiv and Fanbox `Referer` headers, and are deleted automatically once no pending link, saved listing, or
//! download refers to them any more.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::header::{CONTENT_TYPE, REFERER};
use sha2::{Digest, Sha256};

use crate::atomic_file::write_atomically;
use crate::database::Database;
use crate::debug_log::{self, Area};
use crate::process::{ProgramCommand, run_collecting};
use crate::sync::lock;
use crate::tools::{ToolId, ToolManager};

/// The longest edge a shrunk preview keeps, in pixels: 2.5× the largest 256 px tile, scaled down with its own shape.
pub const MAX_EDGE: u32 = 640;
/// Images at or below this size are saved as they came without spawning ffmpeg.
pub const RAW_KEEP_LIMIT: usize = 128 * 1024;
/// The largest picture read from a site.
const DOWNLOAD_LIMIT: u64 = 15 << 20;
/// How long ffmpeg may take over one.
const FFMPEG_TIMEOUT: Duration = Duration::from_secs(60);
/// How long a prune waits after a burst of removals or clears, outlasting the 8 s Undo toast.
const PRUNE_DELAY: Duration = Duration::from_secs(10);
/// How long the worker waits after startup before settling, pruning, and backfilling primary previews.
const STARTUP_DELAY: Duration = Duration::from_secs(8);
/// How long a failing URL isn't tried again on the protocol unless explicitly re-queued (`cache_now`).
const RETRY_AFTER: Duration = Duration::from_secs(5 * 60);
/// Longest URL accepted in base64url.
const MAX_URL_LEN: usize = 4096;
/// Maximum initial item thumbnails cached eagerly in the background for a pre-fetched Pending profile.
pub const PREFETCH_THUMBNAIL_CAP: usize = 60;
/// Image extensions kept in `preview-thumbnails\`.
const EXTENSIONS: [&str; 4] = ["jpg", "png", "webp", "gif"];

const PIXIV_REFERER: &str = "https://www.pixiv.net/";
const FANBOX_REFERER: &str = "https://www.fanbox.cc/";

static PREVIEWS: OnceLock<Arc<PreviewThumbnails>> = OnceLock::new();

/// Gives where preview thumbnails are cached, once, at startup.
pub fn start(previews: Arc<PreviewThumbnails>) {
    let _ = PREVIEWS.set(previews);
}

/// The preview thumbnail cache, once started.
pub fn previews() -> Option<&'static Arc<PreviewThumbnails>> {
    PREVIEWS.get()
}

/// A URL's disk key: 32 lowercase hex characters from SHA-256.
pub fn key_for(url: &str) -> String {
    let hash = Sha256::digest(url.as_bytes());
    hash[..16]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Whether `key` is a 32-char lowercase hex key produced by `key_for`.
pub fn is_key(key: &str) -> bool {
    key.len() == 32
        && key
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Returns the cached image file inside `folder` for `url`, if one is already saved on disk.
pub fn cached_file_in(folder: &Path, url: &str) -> Option<PathBuf> {
    if url.is_empty() || validate_url(url).is_err() {
        return None;
    }
    let key = key_for(url);
    EXTENSIONS
        .iter()
        .map(|extension| folder.join(format!("{key}.{extension}")))
        .find(|path| path.is_file())
}

/// Decodes a base64url-encoded HTTPS URL, rejecting malformed, oversized, non-HTTPS, or hostless addresses.
pub fn decode_url(encoded: &str) -> Result<String, String> {
    let trimmed = encoded.trim_start_matches('/');
    let bytes = URL_SAFE_NO_PAD
        .decode(trimmed)
        .map_err(|_| "not a preview address".to_owned())?;
    let url = String::from_utf8(bytes).map_err(|_| "not a valid UTF-8 address".to_owned())?;
    validate_url(&url)?;
    Ok(url)
}

fn validate_url(url: &str) -> Result<reqwest::Url, String> {
    if url.len() > MAX_URL_LEN {
        return Err("preview address is too long".to_owned());
    }
    let parsed = reqwest::Url::parse(url).map_err(|error| error.to_string())?;
    if parsed.scheme() != "https" {
        return Err(format!("{url} isn't an https address"));
    }
    if parsed.host_str().is_none_or(str::is_empty) {
        return Err(format!("{url} has no host"));
    }
    Ok(parsed)
}

/// The `Referer` header required by Pixiv and Fanbox image servers, if any.
pub fn referer_for(host: &str) -> Option<&'static str> {
    match host.to_ascii_lowercase().as_str() {
        "i.pximg.net" | "s.pximg.net" => Some(PIXIV_REFERER),
        "pixiv.pximg.net" | "downloads.fanbox.cc" => Some(FANBOX_REFERER),
        _ => None,
    }
}

/// Sniffs magic bytes first, then falls back to `content_type`. Returns `None` for non-images (HTML pages, etc.).
pub fn extension_for(bytes: &[u8], content_type: &str) -> Option<&'static str> {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some("jpg");
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("png");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("gif");
    }
    if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    let mime = content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    match mime.as_str() {
        "image/jpeg" | "image/jpg" => Some("jpg"),
        "image/png" => Some("png"),
        "image/webp" => Some("webp"),
        "image/gif" => Some("gif"),
        _ => None,
    }
}

pub fn content_type_for(extension: &str) -> &'static str {
    match extension {
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "image/jpeg",
    }
}

/// ffmpeg arguments to scale `input` down to fit within `MAX_EDGE × MAX_EDGE` while keeping its aspect ratio intact
/// and never upscaling.
pub fn ffmpeg_args(input: &Path, output: &Path) -> Vec<String> {
    [
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostdin",
        "-y",
        "-i",
        &input.display().to_string(),
        "-frames:v",
        "1",
        "-vf",
        &format!(
            "scale='min({MAX_EDGE},iw)':'min({MAX_EDGE},ih)':force_original_aspect_ratio=decrease"
        ),
        "-q:v",
        "4",
        "-update",
        "1",
        &output.display().to_string(),
    ]
    .iter()
    .map(|arg| (*arg).to_owned())
    .collect()
}

/// An image fetched from a site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchedImage {
    pub bytes: Vec<u8>,
    pub extension: &'static str,
}

/// A cached preview image served by the protocol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedImage {
    pub content_type: &'static str,
    pub bytes: Vec<u8>,
}

/// Downloads a preview image and optionally shrinks it via ffmpeg.
pub trait PreviewImageMaker: Send + Sync {
    fn fetch(&self, url: &str) -> Result<FetchedImage, String>;
    fn shrink(&self, input: &Path, output: &Path) -> Result<bool, String>;
}

/// Downloads with Tsundoku's HTTP client (with Pixiv/Fanbox Referer) and shrinks with ffmpeg.
pub struct FfmpegPreviewMaker {
    pub tools: Arc<ToolManager>,
}

impl PreviewImageMaker for FfmpegPreviewMaker {
    fn fetch(&self, url: &str) -> Result<FetchedImage, String> {
        let parsed = validate_url(url)?;
        let client = crate::hosts::client().map_err(|error| format!("{error:?}"))?;
        let mut request = client.get(parsed.clone());
        if let Some(host) = parsed.host_str()
            && let Some(referer) = referer_for(host)
        {
            request = request.header(REFERER, referer);
            if host.eq_ignore_ascii_case("downloads.fanbox.cc")
                && let Some(cookie) = crate::hosts::fanbox::session_header()
            {
                request = request.header(reqwest::header::COOKIE, cookie);
            }
        }
        let response = request.send().map_err(|error| error.to_string())?;
        let status = response.status();
        if !status.is_success() {
            return Err(format!("the site answered {status}"));
        }
        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        let mut bytes = Vec::new();
        response
            .take(DOWNLOAD_LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        if bytes.len() as u64 > DOWNLOAD_LIMIT {
            return Err("larger than 15 MB".to_owned());
        }
        let extension = extension_for(&bytes, &content_type)
            .ok_or_else(|| format!("not a supported image ({content_type})"))?;
        Ok(FetchedImage { bytes, extension })
    }

    fn shrink(&self, input: &Path, output: &Path) -> Result<bool, String> {
        let Some(ffmpeg) = self.tools.executable(ToolId::Ffmpeg) else {
            return Ok(false);
        };
        let command = ProgramCommand::new(ffmpeg).args(ffmpeg_args(input, output));
        let ran = run_collecting(&command, FFMPEG_TIMEOUT).map_err(|error| format!("{error:?}"))?;
        if ran.status.success() && output.exists() {
            Ok(true)
        } else {
            let _ = fs::remove_file(output);
            Err("ffmpeg couldn't read the picture".to_owned())
        }
    }
}

type PauseCheck = Arc<dyn Fn() -> bool + Send + Sync>;

#[derive(Default)]
struct SchedulerState {
    started: bool,
    stopped: bool,
    high: VecDeque<String>,
    low: VecDeque<(i64, String)>,
    prune_at: Option<Instant>,
}

enum NextTask {
    High(String),
    Prune,
    Low(String),
}

struct InFlight {
    outcome: Mutex<Option<Result<CachedImage, String>>>,
    done: Condvar,
}

impl InFlight {
    fn new() -> Self {
        Self {
            outcome: Mutex::new(None),
            done: Condvar::new(),
        }
    }

    fn publish(&self, result: Result<CachedImage, String>) {
        let mut guard = lock(&self.outcome);
        *guard = Some(result);
        self.done.notify_all();
    }

    fn wait(&self) -> Result<CachedImage, String> {
        let mut guard = lock(&self.outcome);
        while guard.is_none() {
            guard = self.done.wait(guard).unwrap_or_else(|e| e.into_inner());
        }
        guard
            .as_ref()
            .cloned()
            .expect("outcome is always set once awakened")
    }
}

/// Ensures an `in_flight` map entry is always removed and waiters awakened even on panic.
struct InFlightGuard<'a> {
    map: &'a Mutex<HashMap<String, Arc<InFlight>>>,
    key: String,
    entry: Arc<InFlight>,
    published: bool,
}

impl<'a> InFlightGuard<'a> {
    fn finish(mut self, result: Result<CachedImage, String>) -> Result<CachedImage, String> {
        self.entry.publish(result.clone());
        self.published = true;
        result
    }
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        if !self.published {
            self.entry.publish(Err(
                "preview thumbnail worker stopped unexpectedly".to_owned()
            ));
        }
        lock(self.map).remove(&self.key);
    }
}

enum Slot {
    Leader(Arc<InFlight>),
    Waiter(Arc<InFlight>),
}

/// Disk cache for Pending, saved listing, and Queue preview images in `<data>\preview-thumbnails\`.
pub struct PreviewThumbnails {
    database: Arc<Database>,
    folder: PathBuf,
    maker: Arc<dyn PreviewImageMaker>,
    scheduler: Mutex<SchedulerState>,
    wake: Condvar,
    pause_check: Mutex<Option<PauseCheck>>,
    in_flight: Mutex<HashMap<String, Arc<InFlight>>>,
    failed: Mutex<HashMap<String, Instant>>,
}

impl Drop for PreviewThumbnails {
    fn drop(&mut self) {
        self.stop();
    }
}

impl PreviewThumbnails {
    pub fn new(
        database: Arc<Database>,
        folder: PathBuf,
        maker: Arc<dyn PreviewImageMaker>,
    ) -> Arc<Self> {
        Arc::new(Self {
            database,
            folder,
            maker,
            scheduler: Mutex::new(SchedulerState::default()),
            wake: Condvar::new(),
            pause_check: Mutex::new(None),
            in_flight: Mutex::new(HashMap::new()),
            failed: Mutex::new(HashMap::new()),
        })
    }

    /// Configures a predicate telling the background worker whether low-priority listing thumbnail caching should pause
    /// (e.g. while `Pause Everything` pauses Downloads).
    pub fn with_pause_check(self: Arc<Self>, check: PauseCheck) -> Arc<Self> {
        *lock(&self.pause_check) = Some(check);
        self
    }

    fn is_low_priority_paused(&self) -> bool {
        let check = lock(&self.pause_check).clone();
        check.is_some_and(|check| check())
    }

    /// Starts the background worker: after startup settles, cleans stale temp files, prunes unreferenced files,
    /// backfills any uncached primary previews, then processes prioritized cache and prune requests.
    pub fn start(self: &Arc<Self>) {
        self.start_with_delay(STARTUP_DELAY);
    }

    #[cfg(test)]
    pub(crate) fn start_immediately(self: &Arc<Self>) {
        self.start_with_delay(Duration::ZERO);
    }

    fn start_with_delay(self: &Arc<Self>, delay: Duration) {
        {
            let mut scheduler = lock(&self.scheduler);
            if scheduler.started {
                return;
            }
            scheduler.started = true;
            scheduler.stopped = false;
        }
        let previews = Arc::downgrade(self);
        thread::spawn(move || {
            if !delay.is_zero() {
                thread::sleep(delay);
            }
            if let Some(previews) = previews.upgrade() {
                previews.settle();
                previews.prune();
                previews.backfill_primary();
            } else {
                return;
            }
            work(&previews);
        });
    }

    /// Stops the background worker if running.
    pub fn stop(&self) {
        let mut scheduler = lock(&self.scheduler);
        scheduler.stopped = true;
        self.wake.notify_all();
    }

    /// Wakes the background worker (for instance after `Pause Everything` unpauses Downloads).
    pub fn wake(&self) {
        self.wake.notify_all();
    }

    /// Enqueues caching `url` at high priority in the background. Without a running worker (tests), nothing happens.
    pub fn cache_soon(&self, url: &str) {
        if url.is_empty() || validate_url(url).is_err() {
            return;
        }
        let mut scheduler = lock(&self.scheduler);
        if !scheduler.started || scheduler.stopped {
            return;
        }
        if !scheduler.high.iter().any(|queued| queued == url) {
            scheduler.high.push_back(url.to_owned());
            self.wake.notify_all();
        }
    }

    /// Enqueues up to `PREFETCH_THUMBNAIL_CAP` item thumbnails for a pre-fetched Pending listing at low priority,
    /// replacing any earlier queued batch for `pending_id`. Without a running worker (tests), nothing happens.
    pub fn cache_listing_soon(&self, pending_id: i64, urls: &[String]) {
        let mut seen = HashSet::new();
        let batch: Vec<String> = urls
            .iter()
            .filter(|url| {
                !url.is_empty() && validate_url(url).is_ok() && seen.insert((*url).clone())
            })
            .take(PREFETCH_THUMBNAIL_CAP)
            .cloned()
            .collect();
        let mut scheduler = lock(&self.scheduler);
        if !scheduler.started || scheduler.stopped {
            return;
        }
        scheduler.low.retain(|(id, _)| *id != pending_id);
        for url in batch {
            scheduler.low.push_back((pending_id, url));
        }
        self.wake.notify_all();
    }

    /// Appends item thumbnails loaded by background Load More / Load New / Load All for `pending_id` without dropping
    /// already queued thumbnails, deduplicating and capping total queued thumbnails per listing at
    /// `PREFETCH_THUMBNAIL_CAP`. Without a running worker (tests), nothing happens.
    pub fn append_listing_soon(&self, pending_id: i64, urls: &[String]) {
        if urls.is_empty() {
            return;
        }
        let mut scheduler = lock(&self.scheduler);
        if !scheduler.started || scheduler.stopped {
            return;
        }
        let mut existing: HashSet<String> = scheduler
            .low
            .iter()
            .filter(|(id, _)| *id == pending_id)
            .map(|(_, url)| url.clone())
            .collect();
        if existing.len() >= PREFETCH_THUMBNAIL_CAP {
            return;
        }
        let mut added = false;
        for url in urls {
            if existing.len() >= PREFETCH_THUMBNAIL_CAP {
                break;
            }
            if url.is_empty() || validate_url(url).is_err() || !existing.insert(url.clone()) {
                continue;
            }
            scheduler.low.push_back((pending_id, url.clone()));
            added = true;
        }
        if added {
            self.wake.notify_all();
        }
    }

    /// Drops any queued low-priority listing thumbnails for `pending_id`.
    pub fn cancel_listing(&self, pending_id: i64) {
        let mut scheduler = lock(&self.scheduler);
        scheduler.low.retain(|(id, _)| *id != pending_id);
    }

    /// Schedules a debounced prune in the background. Without a running worker (tests), nothing happens.
    pub fn prune_soon(&self) {
        let mut scheduler = lock(&self.scheduler);
        if !scheduler.started || scheduler.stopped {
            return;
        }
        scheduler.prune_at = Some(Instant::now() + PRUNE_DELAY);
        self.wake.notify_all();
    }

    /// Serves a preview thumbnail from disk, or lazily fetches and caches it if currently referenced in Pending or the
    /// Queue. Concurrent callers for the same URL share one network fetch.
    pub fn get(&self, encoded: &str) -> Result<CachedImage, String> {
        let url = decode_url(encoded)?;
        let key = key_for(&url);
        if let Some(cached) = self.read_cached(&key) {
            return Ok(cached);
        }
        match self.acquire_slot(&key) {
            Slot::Waiter(entry) => entry.wait(),
            Slot::Leader(entry) => {
                let guard = InFlightGuard {
                    map: &self.in_flight,
                    key: key.clone(),
                    entry,
                    published: false,
                };
                if let Some(cached) = self.read_cached(&key) {
                    return guard.finish(Ok(cached));
                }
                if !self.is_referenced(&url) {
                    return guard.finish(Err(
                        "preview isn't referenced by Pending or Downloads".to_owned()
                    ));
                }
                if let Some(when) = lock(&self.failed).get(&key).copied()
                    && when.elapsed() < RETRY_AFTER
                {
                    return guard.finish(Err("preview failed recently".to_owned()));
                }
                let result = self.fetch_and_store(&key, &url);
                match &result {
                    Ok(_) => {
                        lock(&self.failed).remove(&key);
                    }
                    Err(_) => {
                        lock(&self.failed).insert(key.clone(), Instant::now());
                    }
                }
                guard.finish(result)
            }
        }
    }

    /// Synchronously caches `url` if valid, referenced, and not already cached. Clears any recent failure cooldown.
    /// Returns `Ok(true)` if freshly fetched and written, `Ok(false)` if already cached or unreferenced.
    pub fn cache_now(&self, url: &str) -> Result<bool, String> {
        validate_url(url)?;
        let key = key_for(url);
        lock(&self.failed).remove(&key);
        if self.read_cached(&key).is_some() {
            return Ok(false);
        }
        match self.acquire_slot(&key) {
            Slot::Waiter(entry) => {
                let _ = entry.wait()?;
                Ok(false)
            }
            Slot::Leader(entry) => {
                let guard = InFlightGuard {
                    map: &self.in_flight,
                    key: key.clone(),
                    entry,
                    published: false,
                };
                if self.read_cached(&key).is_some() || !self.is_referenced(url) {
                    let existing = self.read_cached(&key);
                    let _ =
                        guard.finish(existing.ok_or_else(|| "preview isn't referenced".to_owned()));
                    return Ok(false);
                }
                let result = self.fetch_and_store(&key, url);
                if result.is_err() {
                    lock(&self.failed).insert(key.clone(), Instant::now());
                }
                let _ = guard.finish(result)?;
                Ok(true)
            }
        }
    }

    fn acquire_slot(&self, key: &str) -> Slot {
        let mut map = lock(&self.in_flight);
        if let Some(existing) = map.get(key) {
            Slot::Waiter(Arc::clone(existing))
        } else {
            let entry = Arc::new(InFlight::new());
            map.insert(key.to_owned(), Arc::clone(&entry));
            Slot::Leader(entry)
        }
    }

    fn read_cached(&self, key: &str) -> Option<CachedImage> {
        for extension in EXTENSIONS {
            let path = self.folder.join(format!("{key}.{extension}"));
            if let Ok(bytes) = fs::read(&path) {
                return Some(CachedImage {
                    content_type: content_type_for(extension),
                    bytes,
                });
            }
        }
        None
    }

    fn fetch_and_store(&self, key: &str, url: &str) -> Result<CachedImage, String> {
        let fetched = self.maker.fetch(url)?;
        fs::create_dir_all(&self.folder).map_err(|error| error.to_string())?;
        if fetched.bytes.len() <= RAW_KEEP_LIMIT {
            let file = self.folder.join(format!("{key}.{}", fetched.extension));
            write_atomically(&file, &fetched.bytes).map_err(|error| error.to_string())?;
            return Ok(CachedImage {
                content_type: content_type_for(fetched.extension),
                bytes: fetched.bytes,
            });
        }
        let download = self
            .folder
            .join(format!(".download-{key}.{}", fetched.extension));
        let partial = self.folder.join(format!(".part-{key}.jpg"));
        write_atomically(&download, &fetched.bytes).map_err(|error| error.to_string())?;
        let outcome = match self.maker.shrink(&download, &partial) {
            Ok(true) => {
                let target = self.folder.join(format!("{key}.jpg"));
                let moved = fs::rename(&partial, &target).and_then(|()| fs::read(&target));
                match moved {
                    Ok(bytes) => Ok(CachedImage {
                        content_type: "image/jpeg",
                        bytes,
                    }),
                    Err(error) => Err(error.to_string()),
                }
            }
            Ok(false) | Err(_) => {
                let _ = fs::remove_file(&partial);
                let target = self.folder.join(format!("{key}.{}", fetched.extension));
                match fs::rename(&download, &target) {
                    Ok(()) => Ok(CachedImage {
                        content_type: content_type_for(fetched.extension),
                        bytes: fetched.bytes,
                    }),
                    Err(error) => Err(error.to_string()),
                }
            }
        };
        let _ = fs::remove_file(&download);
        let _ = fs::remove_file(&partial);
        outcome
    }

    /// Whether `url` appears as a primary thumbnail, locked cover, `postFiles[].thumbnailUrl`, or
    /// `sharedFiles[].thumbnailUrl` in `pending_links`, `pending_listings` / `pending_listing_items`, or `queue_items`.
    pub fn is_referenced(&self, url: &str) -> bool {
        let connection = self.database.lock();
        let in_pending: bool = connection
            .query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM pending_links
                    WHERE json_extract(video, '$.thumbnailUrl') = ?1
                       OR json_extract(creator, '$.coverUrl') = ?1
                       OR (video IS NOT NULL
                           AND json_type(video, '$.postFiles') = 'array'
                           AND EXISTS (
                               SELECT 1 FROM json_each(pending_links.video, '$.postFiles') AS pf
                               WHERE json_extract(pf.value, '$.thumbnailUrl') = ?1
                           ))
                       OR (video IS NOT NULL
                           AND json_type(video, '$.sharedFiles') = 'array'
                           AND EXISTS (
                               SELECT 1 FROM json_each(pending_links.video, '$.sharedFiles') AS sf
                               WHERE json_extract(sf.value, '$.thumbnailUrl') = ?1
                           ))
                )",
                [url],
                |row| row.get(0),
            )
            .unwrap_or(false);
        if in_pending {
            return true;
        }
        let in_pending_listings: bool = connection
            .query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM pending_listings
                    WHERE json_extract(listing, '$.thumbnailUrl') = ?1
                )",
                [url],
                |row| row.get(0),
            )
            .unwrap_or(false);
        if in_pending_listings {
            return true;
        }
        let in_listing_items: bool = connection
            .query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM pending_listing_items
                    WHERE json_extract(item, '$.video.thumbnailUrl') = ?1
                       OR (json_type(item, '$.video.postFiles') = 'array'
                           AND EXISTS (
                               SELECT 1 FROM json_each(pending_listing_items.item, '$.video.postFiles') AS pf
                               WHERE json_extract(pf.value, '$.thumbnailUrl') = ?1
                           ))
                       OR (json_type(item, '$.video.sharedFiles') = 'array'
                           AND EXISTS (
                               SELECT 1 FROM json_each(pending_listing_items.item, '$.video.sharedFiles') AS sf
                               WHERE json_extract(sf.value, '$.thumbnailUrl') = ?1
                           ))
                )",
                [url],
                |row| row.get(0),
            )
            .unwrap_or(false);
        if in_listing_items {
            return true;
        }
        connection
            .query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM queue_items
                    WHERE json_extract(video, '$.thumbnailUrl') = ?1
                       OR (json_type(video, '$.postFiles') = 'array'
                           AND EXISTS (
                               SELECT 1 FROM json_each(queue_items.video, '$.postFiles') AS pf
                               WHERE json_extract(pf.value, '$.thumbnailUrl') = ?1
                           ))
                       OR (json_type(video, '$.sharedFiles') = 'array'
                           AND EXISTS (
                               SELECT 1 FROM json_each(queue_items.video, '$.sharedFiles') AS sf
                               WHERE json_extract(sf.value, '$.thumbnailUrl') = ?1
                           ))
                )",
                [url],
                |row| row.get(0),
            )
            .unwrap_or(false)
    }

    /// Deduplicated primary thumbnail URLs (plus locked Fanbox covers and saved Pending listing avatars) currently
    /// referenced by `pending_links`, `pending_listings`, and `queue_items`. Intentionally excludes `postFiles` and
    /// `pending_listing_items` so extra multi-image and picker thumbnails never mass-download on startup.
    pub fn primary_urls(&self) -> Vec<String> {
        let connection = self.database.lock();
        let queries = [
            "SELECT json_extract(video, '$.thumbnailUrl') FROM pending_links WHERE video IS NOT NULL",
            "SELECT json_extract(creator, '$.coverUrl') FROM pending_links WHERE creator IS NOT NULL",
            "SELECT json_extract(listing, '$.thumbnailUrl') FROM pending_listings",
            "SELECT json_extract(video, '$.thumbnailUrl') FROM queue_items",
        ];
        let mut seen = HashSet::new();
        let mut urls = Vec::new();
        for query in queries {
            let Ok(mut statement) = connection.prepare(query) else {
                continue;
            };
            let Ok(rows) = statement.query_map([], |row| row.get::<_, Option<String>>(0)) else {
                continue;
            };
            for url in rows.flatten().flatten() {
                if !url.is_empty() && validate_url(&url).is_ok() && seen.insert(url.clone()) {
                    urls.push(url);
                }
            }
        }
        urls
    }

    fn referenced_keys(&self) -> HashSet<String> {
        let connection = self.database.lock();
        let queries = [
            "SELECT json_extract(video, '$.thumbnailUrl') FROM pending_links WHERE video IS NOT NULL",
            "SELECT json_extract(creator, '$.coverUrl') FROM pending_links WHERE creator IS NOT NULL",
            "SELECT json_extract(pf.value, '$.thumbnailUrl')
             FROM pending_links, json_each(pending_links.video, '$.postFiles') AS pf
             WHERE pending_links.video IS NOT NULL AND json_type(pending_links.video, '$.postFiles') = 'array'",
            "SELECT json_extract(sf.value, '$.thumbnailUrl')
             FROM pending_links, json_each(pending_links.video, '$.sharedFiles') AS sf
             WHERE pending_links.video IS NOT NULL AND json_type(pending_links.video, '$.sharedFiles') = 'array'",
            "SELECT json_extract(listing, '$.thumbnailUrl') FROM pending_listings",
            "SELECT json_extract(item, '$.video.thumbnailUrl') FROM pending_listing_items",
            "SELECT json_extract(pf.value, '$.thumbnailUrl')
             FROM pending_listing_items, json_each(pending_listing_items.item, '$.video.postFiles') AS pf
             WHERE json_type(pending_listing_items.item, '$.video.postFiles') = 'array'",
            "SELECT json_extract(sf.value, '$.thumbnailUrl')
             FROM pending_listing_items, json_each(pending_listing_items.item, '$.video.sharedFiles') AS sf
             WHERE json_type(pending_listing_items.item, '$.video.sharedFiles') = 'array'",
            "SELECT json_extract(video, '$.thumbnailUrl') FROM queue_items",
            "SELECT json_extract(pf.value, '$.thumbnailUrl')
             FROM queue_items, json_each(queue_items.video, '$.postFiles') AS pf
             WHERE json_type(queue_items.video, '$.postFiles') = 'array'",
            "SELECT json_extract(sf.value, '$.thumbnailUrl')
             FROM queue_items, json_each(queue_items.video, '$.sharedFiles') AS sf
             WHERE json_type(queue_items.video, '$.sharedFiles') = 'array'",
        ];
        let mut keys = HashSet::new();
        for query in queries {
            let Ok(mut statement) = connection.prepare(query) else {
                continue;
            };
            let Ok(rows) = statement.query_map([], |row| row.get::<_, Option<String>>(0)) else {
                continue;
            };
            for url in rows.flatten().flatten() {
                if !url.is_empty() && validate_url(&url).is_ok() {
                    keys.insert(key_for(&url));
                }
            }
        }
        keys
    }

    /// Fetches any uncached primary thumbnails currently in Pending or the Queue.
    pub fn backfill_primary(&self) {
        for url in self.primary_urls() {
            if let Err(reason) = self.cache_now(&url) {
                debug_log::write(
                    Area::Web,
                    format_args!("Preview thumbnail for {url} couldn't be kept: {reason}"),
                );
            }
        }
    }

    /// Deletes cached files nothing in Pending or the Queue refers to any more. Spares temp files (`.download-*`,
    /// `.part-*`) and keys currently downloading.
    pub fn prune(&self) -> usize {
        let keep = self.referenced_keys();
        let active: HashSet<String> = lock(&self.in_flight).keys().cloned().collect();
        let Ok(entries) = fs::read_dir(&self.folder) else {
            return 0;
        };
        let mut deleted = 0;
        for entry in entries.filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let stem = name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s);
            if (!is_key(stem) || (!keep.contains(stem) && !active.contains(stem)))
                && fs::remove_file(entry.path()).is_ok()
            {
                deleted += 1;
            }
        }
        if deleted > 0 {
            debug_log::write(
                Area::App,
                format_args!("Deleted {deleted} preview thumbnail(s) nothing refers to any more"),
            );
        }
        deleted
    }

    /// Removes leftover `.download-*` and `.part-*` temp files not belonging to an active download.
    pub fn settle(&self) {
        let active: HashSet<String> = lock(&self.in_flight).keys().cloned().collect();
        let Ok(entries) = fs::read_dir(&self.folder) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().into_owned();
            let temp_key = name
                .strip_prefix(".download-")
                .or_else(|| name.strip_prefix(".part-"))
                .and_then(|rest| rest.rsplit_once('.').map(|(stem, _)| stem));
            if let Some(stem) = temp_key
                && !active.contains(stem)
            {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

fn work(previews: &Weak<PreviewThumbnails>) {
    loop {
        let Some(instance) = previews.upgrade() else {
            return;
        };
        let paused = instance.is_low_priority_paused();
        let next = {
            let mut scheduler = lock(&instance.scheduler);
            if scheduler.stopped {
                return;
            }
            if let Some(url) = scheduler.high.pop_front() {
                Some(NextTask::High(url))
            } else if scheduler
                .prune_at
                .is_some_and(|deadline| Instant::now() >= deadline)
            {
                scheduler.prune_at = None;
                Some(NextTask::Prune)
            } else if !paused && let Some((_, url)) = scheduler.low.pop_front() {
                Some(NextTask::Low(url))
            } else {
                if let Some(deadline) = scheduler.prune_at {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    drop(
                        instance
                            .wake
                            .wait_timeout(scheduler, remaining)
                            .unwrap_or_else(|poisoned| poisoned.into_inner()),
                    );
                } else {
                    drop(
                        instance
                            .wake
                            .wait(scheduler)
                            .unwrap_or_else(|poisoned| poisoned.into_inner()),
                    );
                }
                None
            }
        };
        match next {
            Some(NextTask::High(url) | NextTask::Low(url)) => {
                if let Err(reason) = instance.cache_now(&url) {
                    debug_log::write(
                        Area::Web,
                        format_args!("Preview thumbnail for {url} couldn't be kept: {reason}"),
                    );
                }
            }
            Some(NextTask::Prune) => {
                instance.prune();
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender};

    use rusqlite::params;

    use super::*;

    struct FetchGate {
        started: Mutex<Option<Sender<()>>>,
        release: Mutex<Option<Receiver<()>>>,
    }

    struct FakeMaker {
        fetches: AtomicUsize,
        shrinks: AtomicUsize,
        fail_fetch: AtomicBool,
        shrink_mode: Mutex<ShrinkMode>,
        payload: Mutex<Vec<u8>>,
        fetched_urls: Mutex<Vec<String>>,
        fetch_gate: Option<FetchGate>,
    }

    #[derive(Clone, Copy)]
    enum ShrinkMode {
        Succeed,
        NoFfmpeg,
        Error,
    }

    impl FakeMaker {
        fn new(payload: Vec<u8>) -> Arc<Self> {
            Arc::new(Self {
                fetches: AtomicUsize::new(0),
                shrinks: AtomicUsize::new(0),
                fail_fetch: AtomicBool::new(false),
                shrink_mode: Mutex::new(ShrinkMode::Succeed),
                payload: Mutex::new(payload),
                fetched_urls: Mutex::new(Vec::new()),
                fetch_gate: None,
            })
        }

        fn gated(payload: Vec<u8>, started: Sender<()>, release: Receiver<()>) -> Arc<Self> {
            Arc::new(Self {
                fetches: AtomicUsize::new(0),
                shrinks: AtomicUsize::new(0),
                fail_fetch: AtomicBool::new(false),
                shrink_mode: Mutex::new(ShrinkMode::Succeed),
                payload: Mutex::new(payload),
                fetched_urls: Mutex::new(Vec::new()),
                fetch_gate: Some(FetchGate {
                    started: Mutex::new(Some(started)),
                    release: Mutex::new(Some(release)),
                }),
            })
        }
    }

    impl PreviewImageMaker for FakeMaker {
        fn fetch(&self, url: &str) -> Result<FetchedImage, String> {
            if let Some(gate) = &self.fetch_gate {
                if let Some(tx) = lock(&gate.started).take() {
                    let _ = tx.send(());
                }
                if let Some(rx) = lock(&gate.release).take() {
                    let _ = rx.recv();
                }
            }
            self.fetches.fetch_add(1, Ordering::SeqCst);
            lock(&self.fetched_urls).push(url.to_owned());
            if self.fail_fetch.load(Ordering::SeqCst) || url.contains("broken") {
                return Err("the site answered 404".to_owned());
            }
            Ok(FetchedImage {
                bytes: lock(&self.payload).clone(),
                extension: "png",
            })
        }

        fn shrink(&self, _input: &Path, output: &Path) -> Result<bool, String> {
            self.shrinks.fetch_add(1, Ordering::SeqCst);
            match *lock(&self.shrink_mode) {
                ShrinkMode::Succeed => {
                    fs::write(output, b"\xff\xd8\xff\xe0shrunk-jpeg").map_err(|e| e.to_string())?;
                    Ok(true)
                }
                ShrinkMode::NoFfmpeg => Ok(false),
                ShrinkMode::Error => Err("ffmpeg failed".to_owned()),
            }
        }
    }

    struct Setup {
        _temp: tempfile::TempDir,
        folder: PathBuf,
        database: Arc<Database>,
        maker: Arc<FakeMaker>,
        previews: Arc<PreviewThumbnails>,
    }

    impl Drop for Setup {
        fn drop(&mut self) {
            self.previews.stop();
        }
    }

    fn setup(payload: Vec<u8>) -> Setup {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("preview-thumbnails");
        let database = Arc::new(Database::open_in_memory().unwrap());
        let maker = FakeMaker::new(payload);
        let previews = PreviewThumbnails::new(
            Arc::clone(&database),
            folder.clone(),
            Arc::clone(&maker) as Arc<dyn PreviewImageMaker>,
        );
        Setup {
            _temp: temp,
            folder,
            database,
            maker,
            previews,
        }
    }

    fn insert_pending(
        db: &Database,
        id: i64,
        thumbnail: Option<&str>,
        cover: Option<&str>,
        post_files: &[&str],
    ) {
        let video = thumbnail.map(|thumb| {
            let files: Vec<serde_json::Value> = post_files
                .iter()
                .enumerate()
                .map(|(idx, url)| {
                    serde_json::json!({
                        "number": idx + 1,
                        "name": format!("{idx}.jpg"),
                        "video": false,
                        "picked": true,
                        "thumbnailUrl": url,
                    })
                })
                .collect();
            let mut obj = serde_json::json!({
                "site": "instagram",
                "siteName": "instagram.com",
                "videoId": format!("id-{id}"),
                "url": format!("https://instagram.com/p/{id}"),
                "title": format!("Post {id}"),
                "thumbnailUrl": thumb,
            });
            if !files.is_empty() {
                obj["postFiles"] = serde_json::Value::Array(files);
            }
            obj.to_string()
        });
        let creator = cover.map(|url| {
            serde_json::json!({
                "site": "fanbox",
                "id": "creator-1",
                "name": "Creator",
                "coverUrl": url,
            })
            .to_string()
        });
        db.lock()
            .execute(
                "INSERT INTO pending_links (id, link, state, video, missing_js_runtime, start_when_read, added_at, caught, creator)
                 VALUES (?1, ?2, ?3, ?4, 0, 0, 1, 0, ?5)",
                params![
                    id,
                    format!("https://example.com/{id}"),
                    if video.is_some() { "ready" } else { "failed" },
                    video,
                    creator,
                ],
            )
            .unwrap();
    }

    fn insert_queue(db: &Database, id: i64, thumbnail: &str, post_files: &[&str]) {
        let files: Vec<serde_json::Value> = post_files
            .iter()
            .enumerate()
            .map(|(idx, url)| {
                serde_json::json!({
                    "number": idx + 1,
                    "name": format!("{idx}.jpg"),
                    "video": false,
                    "picked": true,
                    "thumbnailUrl": url,
                })
            })
            .collect();
        let mut video = serde_json::json!({
            "site": "instagram",
            "siteName": "instagram.com",
            "videoId": format!("q-{id}"),
            "url": format!("https://instagram.com/p/{id}"),
            "title": format!("Queue {id}"),
            "thumbnailUrl": thumbnail,
        });
        if !files.is_empty() {
            video["postFiles"] = serde_json::Value::Array(files);
        }
        let preset = serde_json::json!({"id": "best", "name": "Best", "arguments": ""}).to_string();
        db.lock()
            .execute(
                "INSERT INTO queue_items (id, video, preset, folder, state, overwrite, added_at, position, folder_chosen)
                 VALUES (?1, ?2, ?3, 'C:\\Downloads', 'waiting', 0, 1, 0, 0)",
                params![id, video.to_string(), preset],
            )
            .unwrap();
    }

    fn encode(url: &str) -> String {
        URL_SAFE_NO_PAD.encode(url.as_bytes())
    }

    #[test]
    fn validates_urls_sniffs_formats_and_preserves_aspect_ratio_in_ffmpeg() {
        let url = "https://i.pximg.net/img-master/img/2026/日本語.jpg?token=abc";
        let key = key_for(url);
        assert!(is_key(&key));
        assert_eq!(decode_url(&encode(url)).unwrap(), url);
        assert!(decode_url(&encode("http://example.com/a.jpg")).is_err());
        assert!(decode_url(&encode("ftp://example.com/a.jpg")).is_err());
        assert!(
            decode_url(&encode(&format!(
                "https://example.com/{}",
                "a".repeat(5000)
            )))
            .is_err()
        );
        assert!(decode_url("not valid base64!").is_err());

        assert_eq!(referer_for("i.pximg.net"), Some(PIXIV_REFERER));
        assert_eq!(referer_for("S.PXIMG.NET"), Some(PIXIV_REFERER));
        assert_eq!(referer_for("pixiv.pximg.net"), Some(FANBOX_REFERER));
        assert_eq!(referer_for("downloads.fanbox.cc"), Some(FANBOX_REFERER));
        assert_eq!(referer_for("pbs.twimg.com"), None);

        assert_eq!(
            extension_for(b"\xff\xd8\xff\xe0", "application/octet-stream"),
            Some("jpg")
        );
        assert_eq!(
            extension_for(b"\x89PNG\r\n\x1a\n", "text/plain"),
            Some("png")
        );
        assert_eq!(extension_for(b"RIFF1234WEBP", ""), Some("webp"));
        assert_eq!(extension_for(b"GIF89a...", ""), Some("gif"));
        assert_eq!(extension_for(b"<!DOCTYPE html>", "text/html"), None);
        assert_eq!(
            extension_for(b"other", "image/jpeg; charset=utf-8"),
            Some("jpg")
        );

        let args = ffmpeg_args(Path::new("in.png"), Path::new("out.jpg"));
        let joined = args.join(" ");
        assert!(joined.contains("force_original_aspect_ratio=decrease"));
        assert!(!joined.contains("crop="));
    }

    #[test]
    fn caches_primary_and_locked_cover_and_serves_subsequent_reads_from_disk() {
        let small_png = b"\x89PNG\r\n\x1a\nsmall".to_vec();
        let setup = setup(small_png.clone());
        let thumb = "https://cdn.example.com/thumb.png?sig=1";
        let cover = "https://pixiv.pximg.net/fanbox/cover.jpeg";
        insert_pending(&setup.database, 1, Some(thumb), None, &[]);
        insert_pending(&setup.database, 2, None, Some(cover), &[]);

        assert_eq!(setup.previews.cache_now(thumb), Ok(true));
        assert_eq!(setup.previews.cache_now(cover), Ok(true));
        assert_eq!(setup.maker.fetches.load(Ordering::SeqCst), 2);
        assert_eq!(
            setup.maker.shrinks.load(Ordering::SeqCst),
            0,
            "<= 128 KB stays raw"
        );

        // Even once upstream fails, disk cache serves with zero network requests.
        setup.maker.fail_fetch.store(true, Ordering::SeqCst);
        let served = setup.previews.get(&encode(thumb)).unwrap();
        assert_eq!(served.bytes, small_png);
        assert_eq!(setup.previews.get(&encode(cover)).unwrap().bytes, small_png);
        assert_eq!(setup.maker.fetches.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn backfill_skips_post_files_and_protocol_caches_them_lazily() {
        let small_png = b"\x89PNG\r\n\x1a\nsmall".to_vec();
        let setup = setup(small_png.clone());
        let primary = "https://cdn.example.com/primary.png";
        let extra1 = "https://cdn.example.com/extra-1.png";
        let extra2 = "https://cdn.example.com/extra-2.png";
        insert_pending(&setup.database, 1, Some(primary), None, &[extra1, extra2]);

        setup.previews.backfill_primary();
        assert_eq!(setup.maker.fetches.load(Ordering::SeqCst), 1);
        assert!(
            setup
                .folder
                .join(format!("{}.png", key_for(primary)))
                .is_file()
        );
        assert!(
            !setup
                .folder
                .join(format!("{}.png", key_for(extra1)))
                .is_file()
        );

        // Expanding Pick Files triggers protocol fetch once for extra1, then disk hits thereafter.
        assert_eq!(
            setup.previews.get(&encode(extra1)).unwrap().bytes,
            small_png
        );
        assert_eq!(setup.maker.fetches.load(Ordering::SeqCst), 2);
        setup.maker.fail_fetch.store(true, Ordering::SeqCst);
        assert_eq!(
            setup.previews.get(&encode(extra1)).unwrap().bytes,
            small_png
        );
        assert_eq!(setup.maker.fetches.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn refuses_unreferenced_urls() {
        let setup = setup(b"\x89PNG\r\n\x1a\nsmall".to_vec());
        let result = setup
            .previews
            .get(&encode("https://attacker.example/secret.png"));
        assert!(result.is_err());
        assert_eq!(setup.maker.fetches.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn shrinks_large_images_with_raw_fallback() {
        let big = [
            b"\x89PNG\r\n\x1a\n".as_slice(),
            &vec![7u8; RAW_KEEP_LIMIT + 64],
        ]
        .concat();
        let setup = setup(big.clone());
        let url_ok = "https://cdn.example.com/big-ok.png";
        let url_no_ffmpeg = "https://cdn.example.com/big-raw.png";
        let url_err_ffmpeg = "https://cdn.example.com/big-err.png";
        insert_pending(
            &setup.database,
            1,
            Some(url_ok),
            None,
            &[url_no_ffmpeg, url_err_ffmpeg],
        );

        let cached_ok = setup.previews.get(&encode(url_ok)).unwrap();
        assert_eq!(cached_ok.content_type, "image/jpeg");
        assert!(
            setup
                .folder
                .join(format!("{}.jpg", key_for(url_ok)))
                .is_file()
        );

        *lock(&setup.maker.shrink_mode) = ShrinkMode::NoFfmpeg;
        let cached_raw = setup.previews.get(&encode(url_no_ffmpeg)).unwrap();
        assert_eq!(cached_raw.content_type, "image/png");
        assert_eq!(cached_raw.bytes.len(), big.len());
        assert!(
            setup
                .folder
                .join(format!("{}.png", key_for(url_no_ffmpeg)))
                .is_file()
        );

        *lock(&setup.maker.shrink_mode) = ShrinkMode::Error;
        let cached_err = setup.previews.get(&encode(url_err_ffmpeg)).unwrap();
        assert_eq!(cached_err.content_type, "image/png");
        assert_eq!(cached_err.bytes.len(), big.len());
        assert!(
            setup
                .folder
                .join(format!("{}.png", key_for(url_err_ffmpeg)))
                .is_file()
        );
    }

    #[test]
    fn keeps_cache_from_pending_through_queue_and_prunes_on_removal() {
        let setup = setup(b"\x89PNG\r\n\x1a\nsmall".to_vec());
        let primary = "https://cdn.example.com/primary.png";
        let extra = "https://cdn.example.com/extra.png";
        insert_pending(&setup.database, 1, Some(primary), None, &[extra]);
        setup.previews.backfill_primary();
        setup.previews.get(&encode(extra)).unwrap();

        // Simulate a temp file left mid-download alongside real files.
        let temp_file = setup.folder.join(".download-abcdef.png");
        fs::write(&temp_file, b"partial").unwrap();

        // Move from Pending to Queue: nothing is deleted by prune().
        setup
            .database
            .lock()
            .execute("DELETE FROM pending_links WHERE id = 1", [])
            .unwrap();
        insert_queue(&setup.database, 10, primary, &[extra]);
        assert_eq!(setup.previews.prune(), 0);
        assert!(temp_file.is_file(), "prune spares temp files");
        assert!(
            setup
                .folder
                .join(format!("{}.png", key_for(primary)))
                .is_file()
        );
        assert!(
            setup
                .folder
                .join(format!("{}.png", key_for(extra)))
                .is_file()
        );

        // settle() cleans stale temp files, and deleting the queue item lets prune() remove both thumbnails.
        setup.previews.settle();
        assert!(!temp_file.exists());
        setup
            .database
            .lock()
            .execute("DELETE FROM queue_items WHERE id = 10", [])
            .unwrap();
        assert_eq!(setup.previews.prune(), 2);
        assert!(
            !setup
                .folder
                .join(format!("{}.png", key_for(primary)))
                .exists()
        );
        assert!(
            !setup
                .folder
                .join(format!("{}.png", key_for(extra)))
                .exists()
        );
    }

    #[test]
    fn deduplicates_concurrent_fetches_for_same_url() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("preview-thumbnails");
        let database = Arc::new(Database::open_in_memory().unwrap());
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let maker = FakeMaker::gated(b"\x89PNG\r\n\x1a\nsmall".to_vec(), started_tx, release_rx);
        let previews = PreviewThumbnails::new(
            Arc::clone(&database),
            folder,
            Arc::clone(&maker) as Arc<dyn PreviewImageMaker>,
        );
        let url = "https://cdn.example.com/shared.png";
        insert_pending(&database, 1, Some(url), None, &[]);

        let encoded = encode(url);
        let p1 = Arc::clone(&previews);
        let p2 = Arc::clone(&previews);
        let e1 = encoded.clone();
        let e2 = encoded;
        let t1 = thread::spawn(move || p1.get(&e1));
        started_rx.recv().unwrap();
        let t2 = thread::spawn(move || p2.get(&e2));
        thread::sleep(Duration::from_millis(50));
        release_tx.send(()).unwrap();
        let r1 = t1.join().unwrap().unwrap();
        let r2 = t2.join().unwrap().unwrap();
        assert_eq!(r1.bytes, r2.bytes);
        assert_eq!(maker.fetches.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn lazy_caches_and_prunes_shared_files_thumbnails() {
        let setup = setup(b"\x89PNG\r\n\x1a\nfake-png".to_vec());
        let shared = "https://downloads.fanbox.cc/images/post/1/thumb.png";
        let shared_json = serde_json::json!({
            "site": "fanbox",
            "siteName": "fanbox.cc",
            "videoId": "1",
            "url": "https://www.fanbox.cc/@creator/posts/1",
            "title": "Post",
            "uploader": "Creator",
            "durationSeconds": null,
            "uploadDate": null,
            "thumbnailUrl": null,
            "bestHeight": null,
            "post": null,
            "files": null,
            "sharedFiles": [{"path": "1 01.png", "size": 100, "picked": true, "thumbnailUrl": shared}]
        })
        .to_string();
        setup
            .database
            .lock()
            .execute(
                "INSERT INTO pending_links (id, link, state, video, missing_js_runtime, start_when_read, added_at, caught, creator) VALUES (50, 'https://www.fanbox.cc/@creator/posts/1', 'ready', ?1, 0, 0, 1, 0, NULL)",
                [shared_json],
            )
            .unwrap();

        assert!(setup.previews.primary_urls().is_empty());
        assert!(setup.previews.is_referenced(shared));
        assert!(setup.previews.get(&encode(shared)).is_ok());
        assert_eq!(setup.previews.prune(), 0);

        setup
            .database
            .lock()
            .execute("DELETE FROM pending_links WHERE id = 50", [])
            .unwrap();
        assert_eq!(setup.previews.prune(), 1);
    }

    type ListingPreviewFixture<'a> = (&'a str, Option<&'a str>, &'a [&'a str], &'a [&'a str]);

    fn insert_pending_listing(
        db: &Database,
        pending_id: i64,
        avatar: Option<&str>,
        items: &[ListingPreviewFixture<'_>],
    ) {
        let connection = db.lock();
        connection
            .execute(
                "INSERT INTO pending_links (id, link, state, video, missing_js_runtime, start_when_read, added_at, caught, creator)
                 VALUES (?1, ?2, 'needsPicking', NULL, 0, 0, 1, 0, NULL)",
                params![pending_id, format!("https://example.com/u/{pending_id}")],
            )
            .unwrap();
        let header = serde_json::json!({
            "kind": "account",
            "title": format!("Account {pending_id}"),
            "uploader": "Creator",
            "siteName": "example.com",
            "url": format!("https://example.com/u/{pending_id}"),
            "thumbnailUrl": avatar,
            "mediaTotal": null,
            "pace": null,
            "newestOnly": true,
        })
        .to_string();
        connection
            .execute(
                "INSERT INTO pending_listings (pending_id, listing, item_count, saved_at)
                 VALUES (?1, ?2, ?3, 1)",
                params![pending_id, header, items.len() as i64],
            )
            .unwrap();
        for (idx, (video_id, thumb, post_files, shared_files)) in items.iter().enumerate() {
            let pf: Vec<serde_json::Value> = post_files
                .iter()
                .enumerate()
                .map(|(n, url)| {
                    serde_json::json!({
                        "number": n + 1,
                        "name": format!("{n}.jpg"),
                        "video": false,
                        "picked": true,
                        "thumbnailUrl": url,
                    })
                })
                .collect();
            let sf: Vec<serde_json::Value> = shared_files
                .iter()
                .enumerate()
                .map(|(n, url)| {
                    serde_json::json!({
                        "path": format!("{n}.jpg"),
                        "size": 100,
                        "picked": true,
                        "thumbnailUrl": url,
                    })
                })
                .collect();
            let saved_item = serde_json::json!({
                "video": {
                    "site": "instagram",
                    "siteName": "instagram.com",
                    "videoId": video_id,
                    "url": format!("https://instagram.com/p/{video_id}"),
                    "title": format!("Item {idx}"),
                    "thumbnailUrl": thumb,
                    "postFiles": pf,
                    "sharedFiles": sf,
                },
                "approximateDate": null,
            })
            .to_string();
            connection
                .execute(
                    "INSERT INTO pending_listing_items (pending_id, site, video_id, item)
                     VALUES (?1, 'instagram', ?2, ?3)",
                    params![pending_id, video_id, saved_item],
                )
                .unwrap();
        }
    }

    #[test]
    fn pending_listing_references_backfill_and_pruning_hand_off_to_queue() {
        let setup = setup(b"\x89PNG\r\n\x1a\nfake-png".to_vec());
        let avatar = "https://cdn.example.com/avatar.png";
        let picked_thumb = "https://cdn.example.com/item-picked.png";
        let unpicked_thumb = "https://cdn.example.com/item-unpicked.png";
        let post_extra = "https://cdn.example.com/item-extra.png";
        let shared_extra = "https://cdn.example.com/item-shared.png";
        insert_pending_listing(
            &setup.database,
            7,
            Some(avatar),
            &[
                ("p1", Some(picked_thumb), &[post_extra], &[]),
                ("p2", Some(unpicked_thumb), &[], &[shared_extra]),
            ],
        );

        assert_eq!(
            setup.previews.primary_urls(),
            vec![avatar.to_owned()],
            "startup backfill includes listing avatar only, never listing items"
        );
        for url in [
            avatar,
            picked_thumb,
            unpicked_thumb,
            post_extra,
            shared_extra,
        ] {
            assert!(
                setup.previews.is_referenced(url),
                "{url} should be referenced"
            );
        }

        setup.previews.backfill_primary();
        assert_eq!(setup.maker.fetches.load(Ordering::SeqCst), 1);

        // Lazily fetch item and gallery thumbnails via the protocol.
        for url in [picked_thumb, unpicked_thumb, post_extra, shared_extra] {
            assert!(setup.previews.get(&encode(url)).is_ok());
        }
        assert_eq!(setup.maker.fetches.load(Ordering::SeqCst), 5);
        assert_eq!(setup.previews.prune(), 0);

        // Pick item p1 into Downloads and forget the Pending listing: only p1's thumbnail survives prune.
        insert_queue(&setup.database, 99, picked_thumb, &[]);
        setup
            .database
            .lock()
            .execute("DELETE FROM pending_listings WHERE pending_id = 7", [])
            .unwrap();
        assert_eq!(setup.previews.prune(), 4);
        assert!(
            setup
                .folder
                .join(format!("{}.png", key_for(picked_thumb)))
                .is_file()
        );
        for gone in [avatar, unpicked_thumb, post_extra, shared_extra] {
            assert!(
                !setup.folder.join(format!("{}.png", key_for(gone))).exists(),
                "{gone} should be pruned once unpicked and removed from Pending"
            );
        }
    }

    #[test]
    fn cached_file_in_resolves_disk_files_and_ignores_invalid_urls() {
        let setup = setup(b"\x89PNG\r\n\x1a\nfake-png".to_vec());
        fs::create_dir_all(&setup.folder).unwrap();
        let url = "https://cdn.example.com/video-thumb.jpg";
        assert_eq!(cached_file_in(&setup.folder, url), None);
        assert_eq!(cached_file_in(&setup.folder, ""), None);
        assert_eq!(
            cached_file_in(&setup.folder, "http://cdn.example.com/a.jpg"),
            None
        );

        let expected = setup.folder.join(format!("{}.webp", key_for(url)));
        fs::write(&expected, b"RIFF1234WEBP").unwrap();
        assert_eq!(cached_file_in(&setup.folder, url), Some(expected));
    }

    #[test]
    fn worker_caps_listing_prioritizes_high_pauses_and_cancels() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("preview-thumbnails");
        let database = Arc::new(Database::open_in_memory().unwrap());
        let maker = FakeMaker::new(b"\x89PNG\r\n\x1a\nfake-png".to_vec());
        let paused = Arc::new(AtomicBool::new(true));
        let paused_flag = Arc::clone(&paused);
        let previews = PreviewThumbnails::new(
            Arc::clone(&database),
            folder.clone(),
            Arc::clone(&maker) as Arc<dyn PreviewImageMaker>,
        )
        .with_pause_check(Arc::new(move || paused_flag.load(Ordering::SeqCst)));

        let high_url = "https://cdn.example.com/high.png";
        insert_pending(&database, 1, Some(high_url), None, &[]);

        // Build 75 unique URLs (plus a duplicate) for listing 10, and 2 URLs for listing 11.
        let mut urls_10: Vec<String> = (0..75)
            .map(|i| format!("https://cdn.example.com/list10-{i}.png"))
            .collect();
        urls_10.insert(1, urls_10[0].clone());
        let items_10: Vec<ListingPreviewFixture<'_>> = urls_10
            .iter()
            .enumerate()
            .map(|(i, url)| {
                let id: &'static str = Box::leak(format!("v10-{i}").into_boxed_str());
                (id, Some(url.as_str()), &[][..], &[][..])
            })
            .collect();
        insert_pending_listing(&database, 10, None, &items_10);

        let urls_11 = vec![
            "https://cdn.example.com/list11-0.png".to_owned(),
            "https://cdn.example.com/list11-1.png".to_owned(),
        ];
        insert_pending_listing(
            &database,
            11,
            None,
            &[
                ("v11-0", Some(&urls_11[0]), &[], &[]),
                ("v11-1", Some(&urls_11[1]), &[], &[]),
            ],
        );

        previews.start_immediately();
        // Wait for startup backfill to cache high_url while paused = true.
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if folder.join(format!("{}.png", key_for(high_url))).is_file() {
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        assert!(folder.join(format!("{}.png", key_for(high_url))).is_file());

        // Queue low-priority batches while paused = true: nothing from low queue should run yet.
        previews.cache_listing_soon(10, &urls_10);
        previews.cache_listing_soon(11, &urls_11);
        thread::sleep(Duration::from_millis(60));
        assert_eq!(maker.fetches.load(Ordering::SeqCst), 1);

        // High-priority cache_soon still runs while paused.
        let urgent_url = "https://cdn.example.com/urgent.png";
        insert_pending(&database, 2, Some(urgent_url), None, &[]);
        previews.cache_soon(urgent_url);
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if folder
                .join(format!("{}.png", key_for(urgent_url)))
                .is_file()
            {
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        assert!(
            folder
                .join(format!("{}.png", key_for(urgent_url)))
                .is_file()
        );
        assert_eq!(maker.fetches.load(Ordering::SeqCst), 2);

        // Cancel listing 11 before unpausing: only listing 10 (capped at 60) should run once woken.
        previews.cancel_listing(11);
        paused.store(false, Ordering::SeqCst);
        previews.wake();

        let expected_total = 2 + PREFETCH_THUMBNAIL_CAP;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if maker.fetches.load(Ordering::SeqCst) >= expected_total {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        thread::sleep(Duration::from_millis(40));
        assert_eq!(maker.fetches.load(Ordering::SeqCst), expected_total);
        assert!(
            !folder
                .join(format!("{}.png", key_for(&urls_11[0])))
                .exists(),
            "cancelled listing thumbnails must not be fetched"
        );
        assert!(
            !folder
                .join(format!(
                    "{}.png",
                    key_for("https://cdn.example.com/list10-65.png")
                ))
                .exists(),
            "items beyond PREFETCH_THUMBNAIL_CAP must stay lazy"
        );
        previews.stop();
    }

    #[test]
    fn cancel_listing_and_requeue_only_affect_target_pending_id() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("preview-thumbnails");
        let database = Arc::new(Database::open_in_memory().unwrap());
        let maker = FakeMaker::new(b"\x89PNG\r\n\x1a\nfake-png".to_vec());
        let paused = Arc::new(AtomicBool::new(true));
        let paused_flag = Arc::clone(&paused);
        let previews = PreviewThumbnails::new(
            Arc::clone(&database),
            folder.clone(),
            Arc::clone(&maker) as Arc<dyn PreviewImageMaker>,
        )
        .with_pause_check(Arc::new(move || paused_flag.load(Ordering::SeqCst)));

        let old_a = "https://cdn.example.com/old-a.png";
        let new_a = "https://cdn.example.com/new-a.png";
        let keep_b = "https://cdn.example.com/keep-b.png";
        insert_pending_listing(
            &database,
            21,
            None,
            &[("a1", Some(old_a), &[], &[]), ("a2", Some(new_a), &[], &[])],
        );
        insert_pending_listing(&database, 22, None, &[("b1", Some(keep_b), &[], &[])]);

        previews.start_immediately();
        // Seed both batches while paused, then replace batch 21 and verify 22 stays queued.
        previews.cache_listing_soon(21, &[old_a.to_owned()]);
        previews.cache_listing_soon(22, &[keep_b.to_owned()]);
        previews.cache_listing_soon(21, &[new_a.to_owned()]);
        {
            let scheduler = lock(&previews.scheduler);
            assert_eq!(
                scheduler.low.iter().cloned().collect::<Vec<_>>(),
                vec![(22, keep_b.to_owned()), (21, new_a.to_owned())]
            );
        }

        // Cancelling 21 drops 21's queued thumbnail while keeping 22 intact.
        previews.cancel_listing(21);
        paused.store(false, Ordering::SeqCst);
        previews.wake();

        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if folder.join(format!("{}.png", key_for(keep_b))).is_file() {
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        thread::sleep(Duration::from_millis(40));
        assert!(folder.join(format!("{}.png", key_for(keep_b))).is_file());
        assert!(!folder.join(format!("{}.png", key_for(old_a))).exists());
        assert!(!folder.join(format!("{}.png", key_for(new_a))).exists());
        previews.stop();
    }

    #[test]
    fn append_listing_soon_keeps_existing_dedupes_and_caps() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("preview-thumbnails");
        let database = Arc::new(Database::open_in_memory().unwrap());
        let maker = FakeMaker::new(b"\x89PNG\r\n\x1a\nfake-png".to_vec());
        let paused = Arc::new(AtomicBool::new(true));
        let paused_flag = Arc::clone(&paused);
        let previews = PreviewThumbnails::new(
            Arc::clone(&database),
            folder,
            maker as Arc<dyn PreviewImageMaker>,
        )
        .with_pause_check(Arc::new(move || paused_flag.load(Ordering::SeqCst)));

        previews.start_immediately();
        let first = "https://cdn.example.com/item-0.png".to_owned();
        let second = "https://cdn.example.com/item-1.png".to_owned();
        previews.cache_listing_soon(31, std::slice::from_ref(&first));

        let mut extra = vec![first.clone(), second.clone()];
        for index in 2..(PREFETCH_THUMBNAIL_CAP + 10) {
            extra.push(format!("https://cdn.example.com/item-{index}.png"));
        }
        previews.append_listing_soon(31, &extra);

        let queued: Vec<String> = {
            let scheduler = lock(&previews.scheduler);
            scheduler
                .low
                .iter()
                .filter(|(id, _)| *id == 31)
                .map(|(_, url)| url.clone())
                .collect()
        };
        assert_eq!(queued.len(), PREFETCH_THUMBNAIL_CAP);
        assert_eq!(queued[0], first);
        assert_eq!(queued[1], second);
        let unique: HashSet<&String> = queued.iter().collect();
        assert_eq!(unique.len(), PREFETCH_THUMBNAIL_CAP);
        previews.stop();
    }
}
