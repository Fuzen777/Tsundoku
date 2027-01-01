//! Links waiting to be started: pasted or dropped several at once, or copied in another app while the clipboard
//! watcher is on (`watcher`), read concurrently across sites in the background (one at a time per site, up to
//! `Downloads at Once`) so each shows what it is, then started into the download queue one by one or all at once. Kept
//! in `tsundoku.db` (`pending_links`), so they come back after a restart.
//!
//! A copied link is held to a stricter standard than one added by hand, since nobody chose it for Tsundoku: yt-dlp
//! reads only sites it knows, and a link nothing can download, or that's downloaded or in the queue already, leaves
//! without a word. With Download Right Away on, the rest start once read.
//!
//! A channel, playlist or account, from wherever it came, is never started from here, since it may hold thousands of
//! items: it waits as `NeedsPicking` until the person picks what to download from it in the preview card's picker,
//! then leaves (`PendingLinks::picked`).

pub mod files;
mod store;
pub mod watcher;

use std::collections::{HashMap, HashSet, VecDeque};

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use self::store::PendingStore;
use crate::browser::{
    BrowserImageBatch, BrowserStream, MAX_SEND_IMAGES, Offer, SentHeader, SentImagesOutcome,
    SentLinkOutcome,
};
use crate::browsers::{self, CookieSource};
use crate::cancel::CancelToken;
use crate::change_notices::{self, ChangeNotices};
use crate::creator_pictures::Creator;
use crate::database::Database;
use crate::debug_log::{self, Area};
use crate::downloads::{
    AdoptedDirect, DirectFile, DownloadError, DownloadQueue, QueueAddOptions, TakenDirect,
    same_browser,
};
use crate::history::History;
use crate::hosts::page_names::NamedFile;
use crate::hosts::{Host, windowed};
use crate::listing::saved::{PendingListingSummary, PendingListings, merge_refresh};
use crate::listing::{self, Listing, ListingKind};
use crate::metadata::{self, Fetched, PreviewError, VideoInfo};
use crate::packages::{PackageError, PackageStore};
use crate::page_files::{Looked, PageItem};
use crate::passwords::{self, Password};
use crate::presets::{Preset, PresetError, PresetManager};
use crate::preview::VideoPreview;
use crate::rules::{self, RuleSubject};
use crate::settings::{AddingSettings, SettingsStore};
use crate::site_limits::SiteWait;
use crate::sites::{self, PacedSite};
use crate::sync::lock;

/// How long the reading thread waits when there's nothing to read before looking again. Adding a link wakes it at
/// once.
const IDLE_WAIT: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PrefetchState {
    /// Queued for background profile pre-fetching.
    Queued,
    /// Currently fetching the initial listing page in the background.
    Fetching,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum LoadMoreState {
    /// Queued for background Load More / Load New / Load All.
    Queued,
    /// Currently loading additional listing pages in the background.
    Loading,
}

/// Live events streamed while a Pending link runs background Load More / Load New / Load All.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum PendingLoadMoreEvent {
    Items {
        #[ts(type = "number")]
        id: i64,
        batch: Box<crate::listing::MoreItems>,
    },
    Progress {
        #[ts(type = "number")]
        id: i64,
        progress: crate::listing::ListingProgress,
    },
    Paused {
        #[ts(type = "number")]
        id: i64,
        site: String,
        #[ts(type = "number")]
        until: i64,
    },
    Resumed {
        #[ts(type = "number")]
        id: i64,
    },
    Finished {
        #[ts(type = "number")]
        id: i64,
        error: Option<PreviewError>,
        item_count: u32,
    },
}

/// Snapshot of a queued or active background Load More / Load New / Load All job for picker re-attachment.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PendingLoadMoreStatus {
    #[ts(type = "number")]
    pub id: i64,
    pub state: LoadMoreState,
    pub read: crate::listing::MoreRead,
    pub progress: Option<crate::listing::ListingProgress>,
    pub pause_site: Option<String>,
    #[ts(type = "number | null")]
    pub pause_until: Option<i64>,
    pub item_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PendingState {
    /// Waiting its turn to be read.
    Waiting,
    /// Being read now.
    Reading,
    /// Read: `preview` says what it is.
    Ready,
    /// Couldn't be read: `error` says why.
    Failed,
    /// Its link needs a password none of the ones Tsundoku knows opens (`passwords::known`), which the person enters
    /// on its row (`PendingLinks::unlock`); `error` says whether one was tried. It isn't failed: it never leaves by
    /// itself, and it starts once a password opens it if it was started.
    NeedsPassword,
    /// A channel, playlist or account: it lists several items, maybe thousands, so nothing starts it (Start, Start All,
    /// Download Right Away, a start before it was read). The person picks what to download from it in the preview
    /// card's picker, after which it leaves (`PendingLinks::picked`); until then it stays, whatever its origin.
    NeedsPicking,
}

/// A link waiting to be started, as the Pending view shows it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PendingLink {
    #[ts(type = "number")]
    pub id: i64,
    pub link: String,
    pub state: PendingState,
    /// Once read: what the link is, whether it was downloaded before and whether it's in the queue, as the preview
    /// card shows them.
    pub preview: Option<VideoPreview>,
    pub error: Option<PreviewError>,
    /// The preset picked for this link, or `None` for the one picked for them all. A post has none.
    pub preset_id: Option<String>,
    /// A folder picked for this link instead of the one the rules give, as a full path.
    pub folder: Option<String>,
    /// A rule picked for this link, by its ID, which decides everything it sets (its folder, preset and file name)
    /// before any other rule, whatever its conditions (`rules::destination`). `None` for the rules as usual.
    pub rule_id: Option<String>,
    /// Started before it was read: it joins the queue once it's read, unless it was downloaded before.
    pub start_when_read: bool,
    /// In seconds since 1970.
    #[ts(type = "number")]
    pub added_at: i64,
    /// Copied in another app and caught by the clipboard watcher. Until it's read, the UI only counts it, since it may
    /// turn out to be nothing to download and leave.
    pub caught: bool,
    /// Read from a file dropped on the window (`files`). Until it's read, the UI only counts it, as a copied link.
    pub from_file: bool,
    /// Sent by a page's Click'n'Load button (`click_n_load`). Until it's read, the UI only counts it, as a copied
    /// link.
    pub from_page: bool,
    /// While it waits to be read, the wait of its site, which answered "too many requests".
    pub hold: Option<SiteWait>,
    /// For a link that needs picking: what its address says it is, or `None` when only reading it said it lists
    /// several items (another site's playlist, or a short link to a listing).
    pub listing: Option<ListingKind>,
    /// The creator of the post it links to (Patreon's, Fanbox's), once a read found them, also when the post can't be
    /// read: their name, and the post's cover when the site shows it anyway.
    pub creator: Option<Creator>,
    /// The creator's picture, kept in the data folder's `creator-pictures\` (`creator_pictures`), by its file name.
    pub creator_picture: Option<String>,
    /// Summary of a listing already fetched and saved in `pending_listings`, if any.
    pub saved_listing: Option<PendingListingSummary>,
    /// Custom file stem or folder name chosen before starting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub custom_name: Option<String>,
    /// Live background profile pre-fetch status for `NeedsPicking` entries, if queued or in flight.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub prefetch_state: Option<PrefetchState>,
    /// Latest background profile pre-fetch failure, cleared once pre-fetch succeeds or is opened manually.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub prefetch_error: Option<PreviewError>,
    /// Live background Load More / Load New / Load All status for `NeedsPicking` entries, if queued or in flight.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub load_more_state: Option<LoadMoreState>,
    /// Latest background Load More / Load New / Load All failure, cleared on retry, refresh, or success.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub load_more_error: Option<PreviewError>,
    /// Named package this link belongs to, if any (`packages`).
    #[serde(default)]
    #[ts(type = "number | null")]
    pub package_id: Option<i64>,
    /// Unified `Browser · Profile · Container` cookie source override for this link.
    #[serde(default)]
    pub cookie_source: Option<CookieSource>,
    /// Previously removed from Pending and re-added via batch, clipboard, feed, or picker (`TSUN-114`).
    #[serde(default)]
    pub removed_before: bool,
    /// Alternate mirrors and alias URLs attached to this pending link (`TSUN-121`).
    #[serde(default)]
    pub mirrors: Vec<crate::mirrors::MirrorEntry>,
    /// For a browser's file, the link the person followed to it, as its page has it: `link` is where it led.
    #[serde(skip)]
    #[ts(skip)]
    pub followed_link: Option<String>,
}

/// What adding links did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AddedLinks {
    pub added: u32,
    /// Links that were already waiting, left as they were.
    pub already_pending: u32,
}

/// Every link in `text`, in order and each once: words that are http or https links, or look like one without
/// "https://" ("youtu.be/…"), with brackets, quotes and a sentence's trailing punctuation around them left out. Other
/// words are skipped, so a pasted paragraph gives only its links.
pub fn links_in(text: &str) -> Vec<String> {
    links_among(text, |_| true)
}

/// The links in text taken off the clipboard without anyone reading it first (Paste Link, Ctrl+V outside a text
/// field, the clipboard shortcut): the words written with "http://" or "https://", as `links_in` finds them. A word
/// without them counts only when it's all there is ("youtu.be/…"): in a copied sentence, "notes.txt" or a word
/// before a full stop would be taken for a link, and nobody saw the text to tell.
pub fn links_in_copy(text: &str) -> Vec<String> {
    let lone_word = text.split_whitespace().nth(1).is_none();
    links_among(text, |word| lone_word || watcher::has_web_scheme(word))
}

/// The words of `text` that are links, among those `counts` takes, in order and each once, without the brackets,
/// quotes and trailing punctuation around them.
fn links_among(text: &str, counts: impl Fn(&str) -> bool) -> Vec<String> {
    let mut links: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let word = word
            .trim_start_matches(['<', '(', '[', '{', '"', '\''])
            .trim_end_matches(['>', ')', ']', '}', '"', '\'', ',', ';', '!', '?']);
        if counts(word)
            && let Some(link) = metadata::normalize_link(word)
            && !links.contains(&link)
        {
            links.push(link);
        }
    }
    links
}

/// The scheme of the links that send a page to Tsundoku: the browser bookmark in Settings → Adding Links opens
/// `tsundoku://add?url=…` with the page it's on, and Windows starts Tsundoku with it, or hands it to the running one.
/// Tsundoku Dev has its own.
pub const SEND_SCHEME: &str = if crate::data_folder::IS_DEV_BUILD {
    "tsundoku-dev"
} else {
    "tsundoku"
};

/// The links a `tsundoku://add?url=…` link sends, each `url` once (`links_in`). Any other link sends none.
pub fn links_in_sent_link(link: &str) -> Vec<String> {
    let Ok(parsed) = reqwest::Url::parse(link) else {
        return Vec::new();
    };
    if parsed.scheme() != SEND_SCHEME || parsed.host_str() != Some("add") {
        return Vec::new();
    }
    let sent: Vec<String> = parsed
        .query_pairs()
        .filter(|(key, _)| key == "url")
        .map(|(_, value)| value.into_owned())
        .collect();
    links_in(&sent.join("\n"))
}

/// Reads what a link is, as the preview card does (`preview::ToolReader`). Tests use a fake.
pub trait LinkReader: Send + Sync {
    /// Without `any_page`, yt-dlp reads only sites it knows (`FetchTools::any_page`), turning others down at once.
    /// `password` opens a link that needs one.
    fn read(
        &self,
        link: &str,
        any_page: bool,
        password: Option<&Password>,
        cookie_source: Option<&CookieSource>,
        rule_id: Option<&str>,
        cancel: &CancelToken,
    ) -> Result<Fetched, PreviewError>;

    /// Reads what a link is, returning any mirror/alias entries discovered even if all candidate reads fail.
    fn read_with_mirrors(
        &self,
        link: &str,
        any_page: bool,
        password: Option<&Password>,
        cookie_source: Option<&CookieSource>,
        rule_id: Option<&str>,
        cancel: &CancelToken,
    ) -> (
        Result<Fetched, PreviewError>,
        Vec<crate::mirrors::MirrorEntry>,
    ) {
        let outcome = self.read(link, any_page, password, cookie_source, rule_id, cancel);
        let mirrors = outcome
            .as_ref()
            .ok()
            .map(|fetched| fetched.mirrors.clone())
            .unwrap_or_default();
        (outcome, mirrors)
    }

    /// Reads a channel, playlist, or account's initial listing page without touching `PreviewService` state.
    fn read_listing(
        &self,
        link: &str,
        _cookie_source: Option<&CookieSource>,
        _rule_id: Option<&str>,
        _cancel: &CancelToken,
    ) -> Result<Listing, PreviewError> {
        Err(listing::not_listable(link))
    }

    /// Reads additional pages of a listing (`Load More` / `Load New` / `Load All`) for a Pending link.
    #[allow(clippy::too_many_arguments)]
    fn read_more(
        &self,
        more: &crate::listing::ListingMore,
        _read: crate::listing::MoreRead,
        _rule_id: Option<&str>,
        _cancel: &CancelToken,
        _on_batch: &mut dyn FnMut(crate::listing::MoreItems) -> Result<u32, PreviewError>,
        _on_pause: &(dyn Fn(Option<i64>) + Sync),
        _on_progress: &(dyn Fn(crate::listing::ListingProgress) + Sync),
    ) -> Result<(), PreviewError> {
        Err(listing::not_listable(&more.link))
    }
}

/// Told when the pending links change, to pass them on to the UI.
pub trait PendingListener: Send + Sync {
    fn changed(&self, links: &[PendingLink]);

    /// A link copied in another app was read and stays: waiting in the pending links, or `started` into the queue.
    /// The app notifies the user while its window is hidden.
    fn copied_link_read(&self, _video: &VideoInfo, _started: bool) {}

    /// A link copied in another app turned out to list several items (`PendingState::NeedsPicking`): it waits in the
    /// pending links for the person to pick from, `listing` saying what it is when its address tells. The app
    /// notifies the user while its window is hidden.
    fn copied_link_to_pick(&self, _link: &str, _listing: Option<ListingKind>) {}

    /// How links get added changed, from Settings or the tray's Watch Clipboard.
    fn options_changed(&self, _options: &AddingSettings) {}

    /// An incoming link folded into an existing Pending link or Queue item as an alternate mirror (`TSUN-121`).
    fn mirror_folded(&self, _folded: &crate::mirrors::FoldedMirror) {}

    /// Live event streamed while a Pending link runs background Load More / Load New / Load All.
    fn load_more_event(&self, _event: &PendingLoadMoreEvent) {}
}

/// What the pending links use.
pub struct PendingServices {
    pub database: Arc<Database>,
    pub history: Arc<History>,
    pub queue: Arc<DownloadQueue>,
    pub presets: Arc<PresetManager>,
    pub settings: Arc<SettingsStore>,
    pub reader: Arc<dyn LinkReader>,
    pub listener: Arc<dyn PendingListener>,
}

/// A link as it's kept: what was read rather than the preview, whose duplicate warning changes as downloads finish.
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    id: i64,
    link: String,
    state: PendingState,
    fetched: Option<Fetched>,
    error: Option<PreviewError>,
    /// The preset picked for this link. For one started before it was read, the one picked for them all then, which
    /// a rule's comes before.
    preset_id: Option<String>,
    /// A folder picked for this link instead of the one the rules give.
    folder: Option<String>,
    /// A rule picked for this link, which decides what it sets before any other.
    rule_id: Option<String>,
    start_when_read: StartWhenRead,
    added_at: i64,
    origin: LinkOrigin,
    /// The password that opens the link: typed on its row, or the one that opened it when it was read (the history's
    /// for the link, or one Tsundoku knows and tried by itself).
    password: Option<Password>,
    /// The creator of the post it links to, as its last read noted them (`creator_pictures::noting`), also when the
    /// post couldn't be read: their picture shows while the post has none of its own.
    creator: Option<Creator>,
    /// Custom file stem or folder name override chosen before starting.
    custom_name: Option<String>,
    /// Direct HTTP browser download metadata kept across restarts (no cookies or request headers).
    direct: Option<DirectFile>,
    /// Named package ID (`packages.id`), if assigned.
    package_id: Option<i64>,
    /// Unified `Browser · Profile · Container` cookie source override.
    cookie_source: Option<CookieSource>,
    /// Set by single-link manual submission so resolved `(site, video_id)` also clears `removed_links`.
    clear_removed_on_read: bool,
    /// Alternate mirrors and alias URLs persisted in `pending_links.mirrors` (`TSUN-121`).
    mirrors: Vec<crate::mirrors::MirrorEntry>,
    /// In-memory ingestion batch ID for Layer 3 same-batch URL-slug mirror cues (`TSUN-121`).
    batch_id: Option<u64>,
    /// True once the user manually switches mirrors, preventing auto-promotion from overriding their choice.
    user_selected_mirror: bool,
}

static NEXT_BATCH_ID: AtomicU64 = AtomicU64::new(1);

/// Where a link came from, which decides how it's read and whether it stays once read (`leaves_once_read`). Kept in
/// `pending_links.caught` as 0 to 3, so a version from before 0.1.54 reads a link from a file as copied, and one from
/// before 0.1.129 a link a page sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinkOrigin {
    /// Pasted, dropped as text, or sent by the clipboard shortcut or a browser.
    Added,
    /// Copied in another app and caught by the clipboard watcher.
    Copied,
    /// Read from a file dropped on the window (`files`), such as a bookmarks export.
    File,
    /// Sent by a page's Click'n'Load button (`click_n_load`): kept as a link from a file is.
    Page,
}

impl LinkOrigin {
    /// Where a link came from, as the debug log says it.
    fn described(self, start_when_read: StartWhenRead) -> &'static str {
        match (self, start_when_read) {
            (Self::Added, StartWhenRead::IfRightAway) => {
                "sent by the clipboard shortcut or a browser"
            }
            (Self::Added, _) => "added in the window",
            (Self::Copied, _) => "copied, caught by the clipboard watcher",
            (Self::File, _) => "from a dropped file",
            (Self::Page, _) => "sent by a Click'n'Load button, or found in a downloaded post",
        }
    }
}

/// How long the pending-changed notices wait after one before sending the next, so a burst of changes (thousands of
/// links added or read) sends a few, each with the list as it is then. Longer for a long list, which takes longer to
/// put together and to show.
/// A link's video with the name it was renamed to in Pending, so the rules that choose its preset by title see it as it
/// will be downloaded.
fn renamed(video: &VideoInfo, custom_name: Option<&str>) -> VideoInfo {
    let mut video = video.clone();
    if let Some(name) = custom_name {
        video.title = name.to_owned();
    }
    video
}

fn change_gap(links: usize) -> Duration {
    if links > 500 {
        Duration::from_secs(1)
    } else {
        Duration::from_millis(250)
    }
}

/// Whether a link not read yet starts once it's read. Kept in `pending_links.start_when_read` as 0, 1 and 2, so a
/// version from before 0.1.35 reads a sent link as started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StartWhenRead {
    /// It waits to be started.
    No,
    /// Started before it was read.
    Yes,
    /// Sent from outside the window (the clipboard shortcut, a browser): it starts once read if Download Right Away
    /// says so for what it turns out to be, by a rule or Settings, as a copied link does.
    IfRightAway,
}

/// One link currently being read: its canonical site key (`site_key`) and cancel token.
struct ActiveRead {
    site: String,
    cancel: CancelToken,
}

/// A queued background pre-fetch request for a `NeedsPicking` Pending profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PrefetchJob {
    id: i64,
    force_refresh: bool,
    manual: bool,
}

/// A queued background Load More / Load New / Load All request for a `NeedsPicking` Pending profile.
#[derive(Debug, Clone)]
struct LoadMoreJob {
    id: i64,
    more: crate::listing::ListingMore,
    read: crate::listing::MoreRead,
}

/// Live state of an active background Load More / Load New / Load All worker.
struct ActiveLoadMore {
    site: String,
    read: crate::listing::MoreRead,
    cancel: CancelToken,
    progress: Option<crate::listing::ListingProgress>,
    pause_site: Option<String>,
    pause_until: Option<i64>,
}

struct RemovedEntry {
    entry: Entry,
    was_removed_before: bool,
}

#[derive(Default)]
struct Contents {
    entries: Vec<Entry>,
    /// The links currently being read concurrently, keyed by entry ID.
    reading: HashMap<i64, ActiveRead>,
    /// Background profile pre-fetch jobs waiting their turn per site.
    prefetch_queue: VecDeque<PrefetchJob>,
    /// Profiles currently fetching their initial listing page in the background, keyed by entry ID.
    prefetching: HashMap<i64, ActiveRead>,
    /// Last background pre-fetch error per `NeedsPicking` entry, cleared on retry, manual open, or success.
    prefetch_errors: HashMap<i64, PreviewError>,
    /// Background Load More / Load New / Load All jobs waiting their turn per site.
    load_more_queue: VecDeque<LoadMoreJob>,
    /// Profiles currently loading additional listing pages in the background, keyed by entry ID.
    loading_more: HashMap<i64, ActiveLoadMore>,
    /// Last background Load More error per `NeedsPicking` entry, cleared on retry, refresh, or success.
    load_more_errors: HashMap<i64, PreviewError>,
    /// When the next link on each site that limits how fast it's read (Instagram, and X, Pixiv or Tumblr with a pause
    /// set) may be read.
    paced_until: HashMap<PacedSite, Instant>,
    /// What the last Remove took, oldest first, for Undo to put back.
    removed: Vec<RemovedEntry>,
    /// In-memory-only browser request headers for direct duplicate entries, keyed by `Entry.id` (never persisted).
    direct_headers: HashMap<i64, Vec<SentHeader>>,
}

pub struct PendingLinks {
    state: Mutex<Contents>,
    /// Wakes the reading thread when there's a link to read.
    wake: Condvar,
    store: PendingStore,
    listings: PendingListings,
    packages: PackageStore,
    history: Arc<History>,
    queue: Arc<DownloadQueue>,
    presets: Arc<PresetManager>,
    settings: Arc<SettingsStore>,
    reader: Arc<dyn LinkReader>,
    listener: Arc<dyn PendingListener>,
    notices: ChangeNotices,
}

impl PendingLinks {
    /// Loads the saved links and starts reading those not read yet across sites. A link that was being read when
    /// the app closed is read again.
    pub fn open(services: PendingServices) -> Result<Arc<Self>, DownloadError> {
        let store = PendingStore::new(Arc::clone(&services.database));
        let entries = store.load()?;
        let listings = PendingListings::new(Arc::clone(&services.database));
        let packages = PackageStore::new(services.database, Arc::clone(&services.settings));
        let picking: Vec<(i64, &str)> = entries
            .iter()
            .filter(|entry| entry.state == PendingState::NeedsPicking)
            .map(|entry| (entry.id, entry.link.as_str()))
            .collect();
        let _ = listings.adopt_legacy(&picking, seconds_since_epoch());
        let _ = listings.prune_orphans();
        let links = Arc::new(Self {
            state: Mutex::new(Contents {
                entries,
                ..Contents::default()
            }),
            wake: Condvar::new(),
            store,
            listings,
            packages,
            history: services.history,
            queue: services.queue,
            presets: services.presets,
            settings: services.settings,
            reader: services.reader,
            listener: services.listener,
            notices: ChangeNotices::default(),
        });
        let reading = Arc::downgrade(&links);
        thread::spawn(move || read_links(&reading));
        let notifying = Arc::downgrade(&links);
        thread::spawn(move || {
            change_notices::send_due(
                &notifying,
                |links| &links.notices,
                |links| change_gap(lock(&links.state).entries.len()),
                Self::send_changes,
            );
        });
        Ok(links)
    }

    /// Every link, oldest first, with what the history and the queue say about it now.
    pub fn list(&self) -> Vec<PendingLink> {
        let (entries, queued, fetching, errors, more_queued, more_loading, more_errors) = {
            let state = lock(&self.state);
            let queued: HashSet<i64> = state.prefetch_queue.iter().map(|job| job.id).collect();
            let fetching: HashSet<i64> = state.prefetching.keys().copied().collect();
            let errors = state.prefetch_errors.clone();
            let more_queued: HashSet<i64> =
                state.load_more_queue.iter().map(|job| job.id).collect();
            let more_loading: HashSet<i64> = state.loading_more.keys().copied().collect();
            let more_errors = state.load_more_errors.clone();
            (
                state.entries.clone(),
                queued,
                fetching,
                errors,
                more_queued,
                more_loading,
                more_errors,
            )
        };
        if entries.is_empty() {
            return Vec::new();
        }
        let has_picking = entries
            .iter()
            .any(|entry| entry.state == PendingState::NeedsPicking);
        let mut summaries = if has_picking {
            self.listings.summaries().unwrap_or_default()
        } else {
            HashMap::new()
        };
        let duplicate_checks: Vec<Option<crate::history::PendingDuplicateCheck<'_>>> = entries
            .iter()
            .map(|entry| {
                entry
                    .fetched
                    .as_ref()
                    .map(|fetched| crate::history::PendingDuplicateCheck {
                        video: &fetched.video,
                        mirrors: &entry.mirrors,
                        direct_file_name: entry
                            .direct
                            .as_ref()
                            .map(|direct| direct.file_name.as_str()),
                        direct_expected_size: entry
                            .direct
                            .as_ref()
                            .and_then(|direct| direct.expected_size),
                    })
            })
            .collect();
        let queue_checks: Vec<Option<(&VideoInfo, &[crate::mirrors::MirrorEntry])>> = entries
            .iter()
            .map(|entry| {
                entry
                    .fetched
                    .as_ref()
                    .map(|fetched| (&fetched.video, entry.mirrors.as_slice()))
            })
            .collect();
        let last_downloads = self
            .history
            .last_downloads_for_pending(&duplicate_checks)
            .unwrap_or_else(|_| vec![None; entries.len()]);
        let in_queue_flags = self.queue.in_queue_flags(&queue_checks);
        let removed_flags = self
            .store
            .removed_flags(&entries)
            .unwrap_or_else(|_| vec![false; entries.len()]);
        let download_right_away = entries
            .iter()
            .any(|entry| entry.start_when_read == StartWhenRead::IfRightAway)
            && self.options().download_right_away;
        entries
            .into_iter()
            .zip(last_downloads)
            .zip(in_queue_flags)
            .zip(removed_flags)
            .map(|(((entry, last_download), in_queue), removed_before)| {
                let id = entry.id;
                let summary = summaries.remove(&id);
                let prefetch_state = if fetching.contains(&id) {
                    Some(PrefetchState::Fetching)
                } else if queued.contains(&id) {
                    Some(PrefetchState::Queued)
                } else {
                    None
                };
                let prefetch_error = errors.get(&id).cloned();
                let load_more_state = if more_loading.contains(&id) {
                    Some(LoadMoreState::Loading)
                } else if more_queued.contains(&id) {
                    Some(LoadMoreState::Queued)
                } else {
                    None
                };
                let load_more_error = more_errors.get(&id).cloned();
                self.present(
                    entry,
                    summary,
                    prefetch_state,
                    prefetch_error,
                    load_more_state,
                    load_more_error,
                    last_download,
                    in_queue,
                    removed_before,
                    download_right_away,
                )
            })
            .collect()
    }

    /// Tells the listener the links changed when a creator's picture was kept or deleted (`creator_pictures`), so
    /// their rows show it.
    pub fn creator_pictures_changed(&self) {
        self.notify();
    }

    /// Tells the listener the links changed when a Pending link's saved listing or ticks changed (`PreviewService`), so
    /// its row updates.
    pub fn listings_changed(&self) {
        self.notify();
    }

    /// Adds links to read, skipping those already here and anything that isn't a link.
    /// A single link submitted manually promotes any prior `Removed Before` memory back to normal.
    pub fn add(&self, links: &[String]) -> Result<AddedLinks, DownloadError> {
        self.add_with_package(links, None)
    }

    /// Adds links to read, optionally assigning all newly inserted entries to `package_id`.
    pub fn add_with_package(
        &self,
        links: &[String],
        package_id: Option<i64>,
    ) -> Result<AddedLinks, DownloadError> {
        if let Some(pkg_id) = package_id {
            self.packages.get(pkg_id)?.ok_or(PackageError::NotFound)?;
            self.packages.touch(pkg_id)?;
        }
        let promote_removed = links.len() == 1;
        self.insert_with_options(
            links,
            LinkOrigin::Added,
            StartWhenRead::No,
            None,
            promote_removed,
            package_id,
        )
    }

    /// Adds the links read from files dropped on the window (`files`), checked as copied links are: those with
    /// nothing to download leave once read, without a word (`leaves_once_read`).
    pub fn add_from_files(&self, links: &[String]) -> Result<AddedLinks, DownloadError> {
        self.insert(links, LinkOrigin::File, StartWhenRead::No)
    }

    /// Adds the links a page's Click'n'Load button sent (`click_n_load`), kept as links from a dropped file are: those
    /// with nothing to download leave once read, without a word, and none starts by itself, whatever Download Right
    /// Away says, since the page sending them can't always be told for sure.
    pub fn add_from_page(&self, links: &[String]) -> Result<AddedLinks, DownloadError> {
        self.insert(links, LinkOrigin::Page, StartWhenRead::No)
    }

    /// Adds links copied in another app (`watcher`), skipping those already here and those the queue or the history
    /// has by the same address. Reading them tells whether anything can download them, and whether it was
    /// downloaded before by another address.
    pub fn catch(&self, links: &[String]) -> Result<AddedLinks, DownloadError> {
        let new: Vec<String> = links
            .iter()
            .filter(|link| {
                let known =
                    self.queue.has_link(link) || self.history.has_link(link).unwrap_or(false);
                if known {
                    debug_log::write(
                        Area::Pending,
                        format_args!(
                            "{link} copied, left out: in Downloads or the history already"
                        ),
                    );
                }
                !known
            })
            .cloned()
            .collect();
        self.insert_with_source(&new, LinkOrigin::Copied, StartWhenRead::No, None)
    }

    /// Adds links sent from outside the window: the clipboard shortcut's, and the page a browser sends
    /// (`links_in_sent_link`). As if pasted, so each shows even when nothing can download it, but started once read
    /// When Download Right Away is on for it (by a rule or Settings), unless it was downloaded before.
    pub fn add_sent(&self, links: &[String]) -> Result<AddedLinks, DownloadError> {
        self.add_sent_with_source(links, None)
    }

    /// Like `add_sent`, attaching an optional resolved `CookieSource` (e.g. browser + container from the extension).
    pub fn add_sent_with_source(
        &self,
        links: &[String],
        cookie_source: Option<CookieSource>,
    ) -> Result<AddedLinks, DownloadError> {
        let cookie_source = cookie_source.and_then(CookieSource::normalized);
        self.insert_with_source(
            links,
            LinkOrigin::Added,
            StartWhenRead::IfRightAway,
            cookie_source,
        )
    }

    /// Sends a browser-intercepted direct file download that matched Downloaded Before to Pending as `Ready`, keeping
    /// non-sensitive `DirectFile` metadata in SQLite across restarts and request headers strictly in memory.
    /// Deduplicates against an existing Pending entry by matching video or download URL while preserving user overrides.
    pub fn add_browser_duplicate(&self, taken: TakenDirect) -> Result<i64, DownloadError> {
        let TakenDirect {
            offer,
            browser,
            size,
            response,
        } = taken;
        drop(response);
        let expected_size = (size > 0).then_some(size);
        let video = crate::downloads::video_for_direct(&offer, expected_size);
        let direct = DirectFile::offered(&offer, &video.title, expected_size, browser);
        let file = windowed::file_offered(&offer);
        let id = {
            let mut state = lock(&self.state);
            let Contents {
                entries,
                direct_headers,
                ..
            } = &mut *state;
            if let Some(entry) = entries.iter_mut().find(|entry| {
                entry
                    .fetched
                    .as_ref()
                    .is_some_and(|known| same_video(&known.video, &video))
                    || entry
                        .direct
                        .as_ref()
                        .is_some_and(|existing| existing.download_url == direct.download_url)
                    || file.as_ref().is_some_and(|file| leads_to(entry, file))
            }) {
                entry.link = direct.download_url.clone();
                entry.state = PendingState::Ready;
                entry.fetched = Some(Fetched {
                    video,
                    missing_js_runtime: false,
                    mirrors: Vec::new(),
                });
                entry.error = None;
                entry.direct = Some(direct);
                self.store.update(entry)?;
                let id = entry.id;
                if offer.headers.is_empty() {
                    direct_headers.remove(&id);
                } else {
                    direct_headers.insert(id, offer.headers);
                }
                debug_log::write(
                    Area::Pending,
                    format_args!(
                        "#{} {} duplicate browser download already in Pending (updated)",
                        id, entry.link
                    ),
                );
                id
            } else {
                let mut entry = Entry {
                    id: 0,
                    link: direct.download_url.clone(),
                    state: PendingState::Ready,
                    fetched: Some(Fetched {
                        video,
                        missing_js_runtime: false,
                        mirrors: Vec::new(),
                    }),
                    error: None,
                    preset_id: None,
                    folder: None,
                    rule_id: None,
                    start_when_read: StartWhenRead::No,
                    added_at: seconds_since_epoch(),
                    origin: LinkOrigin::Added,
                    password: None,
                    creator: None,
                    custom_name: None,
                    direct: Some(direct.clone()),
                    package_id: None,
                    cookie_source: CookieSource::from_parts(
                        direct.browser.as_deref().and_then(browsers::browser_named),
                        None,
                        direct.store_id.as_deref(),
                    ),
                    clear_removed_on_read: false,
                    mirrors: Vec::new(),
                    batch_id: None,
                    user_selected_mirror: false,
                };
                entry.id = self.store.insert(&entry)?;
                let id = entry.id;
                if !offer.headers.is_empty() {
                    direct_headers.insert(id, offer.headers);
                }
                debug_log::write(
                    Area::Pending,
                    format_args!(
                        "#{} {} duplicate browser download sent to Pending",
                        id, entry.link
                    ),
                );
                entries.push(entry);
                id
            }
        };
        self.notify();
        Ok(id)
    }

    /// Gives the queue a download the browser started (`DownloadQueue::take_direct`). One started from the page of a
    /// file whose link waits here (`windowed::file_offered`) is that link's: it leaves with what was picked for it.
    pub fn take_browser_download(&self, taken: TakenDirect) -> Result<i64, DownloadError> {
        let waiting = self.link_offered(&taken.offer);
        let id = self
            .queue
            .take_direct_with(taken, picked_for(waiting.as_ref()))?;
        self.leave_to_browser(waiting)?;
        Ok(id)
    }

    /// The same for a file the browser finished (`DownloadQueue::adopt_direct`).
    pub fn adopt_browser_download(&self, adopted: AdoptedDirect) -> Result<bool, DownloadError> {
        let waiting = self.link_offered(&adopted.offer);
        let was_adopted = self
            .queue
            .adopt_direct_with(adopted, picked_for(waiting.as_ref()))?;
        if was_adopted {
            self.leave_to_browser(waiting)?;
        }
        Ok(was_adopted)
    }

    /// The link that waits for the file a browser's download is.
    fn link_offered(&self, offer: &Offer) -> Option<Entry> {
        let file = windowed::file_offered(offer)?;
        lock(&self.state)
            .entries
            .iter()
            .find(|entry| leads_to(entry, &file))
            .cloned()
    }

    /// Takes out a link whose file the browser started, now in Downloads.
    fn leave_to_browser(&self, waiting: Option<Entry>) -> Result<(), DownloadError> {
        let Some(entry) = waiting else {
            return Ok(());
        };
        {
            let mut state = lock(&self.state);
            if let Some(active) = state.reading.get(&entry.id) {
                active.cancel.cancel();
            }
            state.entries.retain(|known| known.id != entry.id);
            self.store.delete(entry.id)?;
            self.store
                .forget_removed_entries(std::slice::from_ref(&entry))?;
        }
        debug_log::write(
            Area::Pending,
            format_args!(
                "#{} {} started in the browser, sent to Downloads",
                entry.id, entry.link
            ),
        );
        self.notify();
        Ok(())
    }

    /// Adds a browser-detected video stream (`Try This Video` / `Send Media` on `blob:` `<video>`) to Pending as
    /// `Ready` (`StartWhenRead::No`), keeping captured request headers in memory only. Deduplicates against existing
    /// Pending entries by matching video identity or URL while refreshing headers.
    pub fn add_browser_stream(
        &self,
        stream: BrowserStream,
        browser: Option<String>,
    ) -> Result<SentLinkOutcome, DownloadError> {
        let lower = stream.url.trim().to_ascii_lowercase();
        if !lower.starts_with("http://") && !lower.starts_with("https://") {
            return Ok(SentLinkOutcome::Nothing);
        }
        let (video, mut direct_file) = crate::downloads::video_for_stream(&stream);
        if let Some(file) = &mut direct_file {
            file.browser = browser;
        }
        let mut outcome = SentLinkOutcome::Pending;
        {
            let mut state = lock(&self.state);
            let Contents {
                entries,
                direct_headers,
                ..
            } = &mut *state;
            if let Some(entry) = entries.iter_mut().find(|entry| {
                entry
                    .fetched
                    .as_ref()
                    .is_some_and(|known| same_video(&known.video, &video))
                    || entry.link == stream.url
            }) {
                entry.link = stream.url.clone();
                entry.state = PendingState::Ready;
                entry.fetched = Some(Fetched {
                    video,
                    missing_js_runtime: false,
                    mirrors: Vec::new(),
                });
                entry.error = None;
                entry.direct = direct_file;
                self.store.update(entry)?;
                let id = entry.id;
                if stream.headers.is_empty() {
                    direct_headers.remove(&id);
                } else {
                    direct_headers.insert(id, stream.headers);
                }
                debug_log::write(
                    Area::Pending,
                    format_args!(
                        "#{} {} browser video stream already in Pending (updated)",
                        id, entry.link
                    ),
                );
                outcome = SentLinkOutcome::AlreadyHere;
            } else {
                let mut entry = Entry {
                    id: 0,
                    link: stream.url.clone(),
                    state: PendingState::Ready,
                    fetched: Some(Fetched {
                        video,
                        missing_js_runtime: false,
                        mirrors: Vec::new(),
                    }),
                    error: None,
                    preset_id: None,
                    folder: None,
                    rule_id: None,
                    start_when_read: StartWhenRead::No,
                    added_at: seconds_since_epoch(),
                    origin: LinkOrigin::Added,
                    password: None,
                    creator: None,
                    custom_name: None,
                    cookie_source: CookieSource::from_parts(
                        direct_file
                            .as_ref()
                            .and_then(|file| file.browser.as_deref())
                            .and_then(browsers::browser_named),
                        None,
                        stream.store_id.as_deref(),
                    ),
                    direct: direct_file,
                    package_id: None,
                    clear_removed_on_read: false,
                    mirrors: Vec::new(),
                    batch_id: None,
                    user_selected_mirror: false,
                };
                entry.id = self.store.insert(&entry)?;
                let id = entry.id;
                if !stream.headers.is_empty() {
                    direct_headers.insert(id, stream.headers);
                }
                debug_log::write(
                    Area::Pending,
                    format_args!(
                        "#{} {} browser video stream added to Pending",
                        id, entry.link
                    ),
                );
                entries.push(entry);
            }
        }
        self.notify();
        Ok(outcome)
    }

    /// Adds a batch of scanned images from the browser extension popup to Pending as `Ready` (`StartWhenRead::No`),
    /// optionally grouping them into a named package (reusing an active case-insensitive match or creating/resurrecting
    /// one in the default download folder). Request headers stay strictly in memory.
    pub fn add_browser_images(
        &self,
        batch: BrowserImageBatch,
        browser: Option<String>,
    ) -> Result<SentImagesOutcome, DownloadError> {
        let mut seen_urls = HashSet::new();
        let mut images = Vec::new();
        for mut image in batch.images {
            let trimmed = image.url.trim().to_owned();
            let lower = trimmed.to_ascii_lowercase();
            if !lower.starts_with("http://") && !lower.starts_with("https://") {
                continue;
            }
            if !seen_urls.insert(trimmed.clone()) {
                continue;
            }
            image.url = trimmed;
            images.push(image);
            if images.len() >= MAX_SEND_IMAGES {
                break;
            }
        }
        if images.is_empty() {
            return Ok(SentImagesOutcome::default());
        }

        let package_id = self.package_named(batch.package_name.as_deref())?;
        let page_url = batch
            .page_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let files = images
            .iter()
            .map(|image| {
                crate::downloads::video_for_browser_image(
                    image,
                    page_url,
                    batch.store_id.as_deref(),
                    browser.clone(),
                )
            })
            .collect();
        let (added, already_here) = self.insert_direct_files(files, package_id, &batch.headers)?;
        Ok(SentImagesOutcome {
            added,
            already_here,
            package_id,
        })
    }

    /// Adds what was picked from a page (`page_files`): its files as `Ready`, as the browser's images are, and its links
    /// to read. All go in the package named `package_name`. The links are web links; torrents go elsewhere.
    pub fn add_page_files(
        &self,
        looked: &Looked,
        files: &[&PageItem],
        links: &[String],
        package_name: &str,
    ) -> Result<SentImagesOutcome, DownloadError> {
        let package_id = self.package_named(Some(package_name))?;
        let page_url = looked.files.url.as_str();
        let files = files
            .iter()
            .map(|item| {
                crate::downloads::video_for_page_file(
                    &item.url,
                    item.name.clone(),
                    crate::downloads::PageFileSource {
                        page_url: Some(page_url),
                        store_id: looked.store_id.as_deref(),
                        browser: looked.browser.clone(),
                    },
                    (item.group == crate::file_types::IMAGES).then(|| item.url.clone()),
                    None,
                )
            })
            .collect();
        let headers = [SentHeader {
            name: "Referer".to_owned(),
            value: page_url.to_owned(),
        }];
        let (mut added, mut already_here) =
            self.insert_direct_files(files, package_id, &headers)?;
        if !links.is_empty() {
            let outcome = self.add_with_package(links, package_id)?;
            added += outcome.added;
            already_here += outcome.already_pending;
        }
        Ok(SentImagesOutcome {
            added,
            already_here,
            package_id,
        })
    }

    /// The package of this name in use, else a new one in the download folder. `None` without a name.
    fn package_named(&self, name: Option<&str>) -> Result<Option<i64>, DownloadError> {
        let Some(name) = name.map(str::trim).filter(|name| !name.is_empty()) else {
            return Ok(None);
        };
        let overview = self.packages.overview()?;
        if let Some(active) = overview
            .active
            .into_iter()
            .find(|package| package.name.eq_ignore_ascii_case(name))
        {
            let _ = self.packages.touch(active.id);
            return Ok(Some(active.id));
        }
        let package = self.packages.create_or_resurrect(name, "", true, None)?;
        Ok(Some(package.id))
    }

    /// Adds files found on a page as `Ready`, keeping the request `headers` in memory only. One that's here already
    /// joins the package when it has none. How many were added, and how many were here.
    fn insert_direct_files(
        &self,
        files: Vec<(VideoInfo, DirectFile)>,
        package_id: Option<i64>,
        headers: &[SentHeader],
    ) -> Result<(u32, u32), DownloadError> {
        let batch_id = (files.len() >= 2).then(|| NEXT_BATCH_ID.fetch_add(1, Ordering::Relaxed));
        let added_at = seconds_since_epoch();
        let (mut added, mut already_here) = (0, 0);
        let mut changed = false;
        {
            let mut state = lock(&self.state);
            let Contents {
                entries,
                direct_headers,
                ..
            } = &mut *state;
            for (video, direct) in files {
                if let Some(entry) = entries.iter_mut().find(|entry| {
                    entry.link == direct.download_url
                        || entry
                            .fetched
                            .as_ref()
                            .is_some_and(|known| same_video(&known.video, &video))
                }) {
                    if !headers.is_empty() {
                        direct_headers.insert(entry.id, headers.to_vec());
                    }
                    if entry.package_id.is_none() && package_id.is_some() {
                        entry.package_id = package_id;
                        self.store.update(entry)?;
                        changed = true;
                    }
                    already_here += 1;
                    continue;
                }
                let mut entry = Entry {
                    id: 0,
                    link: direct.download_url.clone(),
                    state: PendingState::Ready,
                    fetched: Some(Fetched {
                        video,
                        missing_js_runtime: false,
                        mirrors: Vec::new(),
                    }),
                    error: None,
                    preset_id: None,
                    folder: None,
                    rule_id: None,
                    start_when_read: StartWhenRead::No,
                    added_at,
                    origin: LinkOrigin::Added,
                    password: None,
                    creator: None,
                    custom_name: None,
                    cookie_source: CookieSource::from_parts(
                        direct.browser.as_deref().and_then(browsers::browser_named),
                        None,
                        direct.store_id.as_deref(),
                    ),
                    direct: Some(direct),
                    package_id,
                    clear_removed_on_read: false,
                    mirrors: Vec::new(),
                    batch_id,
                    user_selected_mirror: false,
                };
                entry.id = self.store.insert(&entry)?;
                if !headers.is_empty() {
                    direct_headers.insert(entry.id, headers.to_vec());
                }
                entries.push(entry);
                added += 1;
                changed = true;
            }
        }
        if changed {
            self.notify();
        }
        Ok((added, already_here))
    }

    /// Adds a link pasted or dropped in the window that lists several items (its address says so, or the preview card
    /// read it as a listing), to be picked from in Pending: it waits there as `NeedsPicking` at once, since there's
    /// nothing to read. A link here already by the same address waits to be picked from too (one being read becomes so
    /// once read), and a second link to a listing waiting already (`listing_here_already`) isn't added. Answers the ID
    /// of the link that waits, for the picker to keep its ticks for.
    pub fn add_to_pick(&self, link: &str) -> Result<i64, DownloadError> {
        self.add_to_pick_with_source(link, None)
    }

    /// Like `add_to_pick`, attaching an optional unified `CookieSource`.
    pub fn add_to_pick_with_source(
        &self,
        link: &str,
        cookie_source: Option<&CookieSource>,
    ) -> Result<i64, DownloadError> {
        let link = metadata::normalize_link(link).ok_or(DownloadError::NotFound)?;
        let cookie_source = cookie_source.cloned().and_then(CookieSource::normalized);
        let auto_prefetch = self.settings.get().adding.prefetch_profiles;
        let mut queued_prefetch = false;
        let id = {
            let mut state = lock(&self.state);
            let mut became_picking = false;
            let id = if let Some(entry) = state
                .entries
                .iter_mut()
                .find(|entry| entry.link == link && entry.cookie_source == cookie_source)
            {
                if !matches!(
                    entry.state,
                    PendingState::NeedsPicking | PendingState::Reading
                ) {
                    entry.state = PendingState::NeedsPicking;
                    entry.error = None;
                    entry.start_when_read = StartWhenRead::No;
                    self.store.update(entry)?;
                    became_picking = true;
                }
                entry.id
            } else if let Some(page) = listing::listing_link(&link).map(|listing| listing.link)
                && let Some(entry) = state.entries.iter().find(|entry| {
                    entry.state == PendingState::NeedsPicking
                        && entry.cookie_source == cookie_source
                        && listing::listing_link(&entry.link)
                            .is_some_and(|listing| listing.link == page)
                })
            {
                return Ok(entry.id);
            } else {
                let mut entry = Entry {
                    id: 0,
                    link,
                    state: PendingState::NeedsPicking,
                    fetched: None,
                    error: None,
                    preset_id: None,
                    folder: None,
                    rule_id: None,
                    start_when_read: StartWhenRead::No,
                    added_at: seconds_since_epoch(),
                    origin: LinkOrigin::Added,
                    password: None,
                    creator: None,
                    custom_name: None,
                    direct: None,
                    package_id: None,
                    cookie_source,
                    clear_removed_on_read: false,
                    mirrors: Vec::new(),
                    batch_id: None,
                    user_selected_mirror: false,
                };
                entry.id = self.store.insert(&entry)?;
                let id = entry.id;
                debug_log::write(
                    Area::Pending,
                    format_args!(
                        "#{id} {} added in the window, waits to be picked from",
                        entry.link
                    ),
                );
                state.entries.push(entry);
                became_picking = true;
                id
            };
            if auto_prefetch && became_picking {
                queued_prefetch = self.queue_prefetch_if_needed(&mut state, id, false, false);
            }
            id
        };
        if queued_prefetch {
            self.wake.notify_all();
        }
        self.notify();
        Ok(id)
    }

    /// Manually queues background initial-page pre-fetching for `ids` (`NeedsPicking` entries only).
    /// When `force_refresh` is `false`, profiles that already have a saved listing are skipped. Returns how many
    /// jobs were queued.
    pub fn prefetch(&self, ids: &[i64], force_refresh: bool) -> usize {
        let mut queued = 0;
        let mut cancel_thumbnails = Vec::new();
        let mut cancelled_queued_more = Vec::new();
        {
            let mut state = lock(&self.state);
            for &id in ids {
                if force_refresh {
                    let is_picking = state
                        .entries
                        .iter()
                        .any(|entry| entry.id == id && entry.state == PendingState::NeedsPicking);
                    if is_picking {
                        let (_, dequeued) = self.drop_load_more_for(&mut state, &[id]);
                        cancelled_queued_more.extend(dequeued);
                    }
                }
                if self.queue_prefetch_if_needed(&mut state, id, force_refresh, true) {
                    queued += 1;
                    if force_refresh {
                        cancel_thumbnails.push(id);
                    }
                }
            }
        }
        if !cancel_thumbnails.is_empty()
            && let Some(previews) = crate::preview_thumbnails::previews()
        {
            for id in cancel_thumbnails {
                previews.cancel_listing(id);
            }
        }
        for id in cancelled_queued_more {
            let item_count = self.listing_item_count(id);
            self.listener
                .load_more_event(&PendingLoadMoreEvent::Finished {
                    id,
                    error: None,
                    item_count,
                });
        }
        if queued > 0 {
            self.wake.notify_all();
            self.notify();
        }
        queued
    }

    /// Cancels queued or active background pre-fetching for `ids` (and clears stale pre-fetch errors for them).
    pub fn cancel_prefetch(&self, ids: &[i64]) {
        let changed = {
            let mut state = lock(&self.state);
            self.drop_prefetch_for(&mut state, ids)
        };
        if let Some(previews) = crate::preview_thumbnails::previews() {
            for &id in ids {
                previews.cancel_listing(id);
            }
        }
        if changed {
            self.wake.notify_all();
            self.notify();
        }
    }

    /// Queues background Load More / Load New / Load All for a `NeedsPicking` Pending profile so it keeps running
    /// per site if the picker closes and persists every batch to `pending_listings`.
    pub fn load_more(
        &self,
        id: i64,
        more: crate::listing::ListingMore,
        read: crate::listing::MoreRead,
    ) -> Result<LoadMoreState, DownloadError> {
        let result = {
            let mut state = lock(&self.state);
            let entry = state
                .entries
                .iter()
                .find(|entry| entry.id == id)
                .ok_or(DownloadError::NotFound)?;
            if entry.state != PendingState::NeedsPicking {
                return Err(DownloadError::WrongState);
            }
            if state.loading_more.contains_key(&id) {
                return Ok(LoadMoreState::Loading);
            }
            self.drop_prefetch_for(&mut state, &[id]);
            state.load_more_errors.remove(&id);
            if let Some(existing) = state.load_more_queue.iter_mut().find(|job| job.id == id) {
                existing.more = more;
                existing.read = read;
            } else {
                state
                    .load_more_queue
                    .push_back(LoadMoreJob { id, more, read });
            }
            LoadMoreState::Queued
        };
        self.wake.notify_all();
        self.notify();
        Ok(result)
    }

    /// Cancels queued or active background Load More / Load New / Load All jobs for `ids`, keeping already saved items.
    pub fn cancel_load_more(&self, ids: &[i64]) {
        let (changed, dequeued) = {
            let mut state = lock(&self.state);
            self.drop_load_more_for(&mut state, ids)
        };
        for id in dequeued {
            let item_count = self.listing_item_count(id);
            self.listener
                .load_more_event(&PendingLoadMoreEvent::Finished {
                    id,
                    error: None,
                    item_count,
                });
        }
        if changed {
            self.wake.notify_all();
            self.notify();
        }
    }

    /// Returns the live status of a queued or active background Load More job for picker re-attachment.
    pub fn load_more_status(&self, id: i64) -> Option<PendingLoadMoreStatus> {
        let status = {
            let state = lock(&self.state);
            if let Some(active) = state.loading_more.get(&id) {
                Some(PendingLoadMoreStatus {
                    id,
                    state: LoadMoreState::Loading,
                    read: active.read,
                    progress: active.progress.clone(),
                    pause_site: active.pause_site.clone(),
                    pause_until: active.pause_until,
                    item_count: 0,
                })
            } else {
                state
                    .load_more_queue
                    .iter()
                    .find(|job| job.id == id)
                    .map(|job| PendingLoadMoreStatus {
                        id,
                        state: LoadMoreState::Queued,
                        read: job.read,
                        progress: None,
                        pause_site: None,
                        pause_until: None,
                        item_count: 0,
                    })
            }
        }?;
        let item_count = self.listing_item_count(id);
        Some(PendingLoadMoreStatus {
            item_count,
            ..status
        })
    }

    fn listing_item_count(&self, id: i64) -> u32 {
        self.listings
            .summaries()
            .ok()
            .and_then(|summaries| summaries.get(&id).map(|summary| summary.item_count))
            .unwrap_or(0)
    }

    fn queue_prefetch_if_needed(
        &self,
        state: &mut Contents,
        id: i64,
        force_refresh: bool,
        manual: bool,
    ) -> bool {
        let Some(entry) = state.entries.iter().find(|entry| entry.id == id) else {
            return false;
        };
        if entry.state != PendingState::NeedsPicking {
            return false;
        }
        if state.prefetching.contains_key(&id)
            || state.loading_more.contains_key(&id)
            || state.load_more_queue.iter().any(|job| job.id == id)
        {
            return false;
        }
        if let Some(existing) = state.prefetch_queue.iter_mut().find(|job| job.id == id) {
            let mut promoted = false;
            if manual && !existing.manual {
                existing.manual = true;
                promoted = true;
            }
            if force_refresh && !existing.force_refresh {
                existing.force_refresh = true;
                promoted = true;
            }
            if promoted {
                state.prefetch_errors.remove(&id);
            }
            return promoted;
        }
        if !force_refresh && self.listings.has(id).unwrap_or(false) {
            return false;
        }
        state.prefetch_errors.remove(&id);
        state.prefetch_queue.push_back(PrefetchJob {
            id,
            force_refresh,
            manual,
        });
        true
    }

    fn drop_prefetch_for(&self, state: &mut Contents, ids: &[i64]) -> bool {
        let mut changed = false;
        let before_queue = state.prefetch_queue.len();
        state.prefetch_queue.retain(|job| !ids.contains(&job.id));
        if state.prefetch_queue.len() != before_queue {
            changed = true;
        }
        for id in ids {
            if let Some(active) = state.prefetching.get(id) {
                active.cancel.cancel();
                changed = true;
            }
            if state.prefetch_errors.remove(id).is_some() {
                changed = true;
            }
        }
        changed
    }

    /// Cancels queued or active background Load More jobs for `ids`, returning `(changed, dequeued_ids)` so callers
    /// can emit `Finished` outside the state lock for jobs that never started running.
    fn drop_load_more_for(&self, state: &mut Contents, ids: &[i64]) -> (bool, Vec<i64>) {
        let mut changed = false;
        let mut dequeued = Vec::new();
        let mut kept = VecDeque::with_capacity(state.load_more_queue.len());
        while let Some(job) = state.load_more_queue.pop_front() {
            if ids.contains(&job.id) {
                dequeued.push(job.id);
                changed = true;
            } else {
                kept.push_back(job);
            }
        }
        state.load_more_queue = kept;
        for id in ids {
            if let Some(active) = state.loading_more.get(id) {
                active.cancel.cancel();
                changed = true;
            }
            if state.load_more_errors.remove(id).is_some() {
                changed = true;
            }
        }
        (changed, dequeued)
    }

    /// Starts every link Start All would (`starts_with_all`), each video with its own preset or `preset_id`. How many
    /// were started.
    pub fn start_all(&self, preset_id: &str) -> Result<usize, DownloadError> {
        let ids: Vec<i64> = self
            .list()
            .iter()
            .filter(|link| starts_with_all(link))
            .map(|link| link.id)
            .collect();
        self.start(&ids, preset_id)?;
        Ok(ids.len())
    }

    /// How links get added besides pasting them: the clipboard watcher and Download Right Away.
    pub fn options(&self) -> AddingSettings {
        self.settings.get().adding
    }

    /// Saves how links get added. Turning the watcher on leaves alone what's already copied; it catches what's
    /// copied next. Turning it on or off ends Pause Everything's pause of it, since the person's own switch says what
    /// they want now.
    pub fn set_options(&self, options: AddingSettings) -> Result<AddingSettings, DownloadError> {
        self.settings
            .update(|settings| {
                if settings.adding.watch_clipboard != options.watch_clipboard {
                    settings.paused.clipboard = false;
                }
                settings.adding = options;
            })
            .map_err(|error| DownloadError::Storage {
                detail: error.to_string(),
            })?;
        if !options.prefetch_profiles {
            let dropped = {
                let mut state = lock(&self.state);
                let before = state.prefetch_queue.len();
                state.prefetch_queue.retain(|job| job.manual);
                state.prefetch_queue.len() != before
            };
            if dropped {
                self.notify();
            }
        }
        self.listener.options_changed(&options);
        Ok(options)
    }

    /// Whether the clipboard watcher catches copies now: Watch Clipboard is on and Pause Everything hasn't paused it.
    pub fn watching(&self) -> bool {
        let settings = self.settings.get();
        settings.adding.watch_clipboard && !settings.paused.clipboard
    }

    /// Built-in `Skip from Clipboard` rule evaluated against copies caught by automatic clipboard watching.
    pub(crate) fn skip_clipboard_rule(&self) -> crate::rules::SkipRule {
        self.settings.get().rules.skip_clipboard
    }

    /// Pauses or resumes the clipboard watcher for Pause Everything (`pause`), saved at once; Watch Clipboard stays as
    /// it is. What's copied while it's paused is never caught.
    pub fn set_clipboard_paused(&self, paused: bool) -> Result<(), DownloadError> {
        if self.settings.get().paused.clipboard == paused {
            return Ok(());
        }
        self.settings
            .update(|settings| settings.paused.clipboard = paused)
            .map_err(|error| DownloadError::Storage {
                detail: error.to_string(),
            })?;
        debug_log::write(
            Area::Adding,
            format_args!(
                "clipboard watcher {} (Pause Everything)",
                if paused { "paused" } else { "resumed" }
            ),
        );
        Ok(())
    }

    /// Adds links, saved together in one go, since a file can hold thousands.
    fn insert(
        &self,
        links: &[String],
        origin: LinkOrigin,
        start_when_read: StartWhenRead,
    ) -> Result<AddedLinks, DownloadError> {
        self.insert_with_source(links, origin, start_when_read, None)
    }

    fn insert_with_source(
        &self,
        links: &[String],
        origin: LinkOrigin,
        start_when_read: StartWhenRead,
        cookie_source: Option<CookieSource>,
    ) -> Result<AddedLinks, DownloadError> {
        self.insert_with_options(links, origin, start_when_read, cookie_source, false, None)
    }

    fn insert_with_options(
        &self,
        links: &[String],
        origin: LinkOrigin,
        start_when_read: StartWhenRead,
        cookie_source: Option<CookieSource>,
        promote_removed: bool,
        package_id: Option<i64>,
    ) -> Result<AddedLinks, DownloadError> {
        let mut outcome = AddedLinks {
            added: 0,
            already_pending: 0,
        };
        let mut promoted_existing = false;
        {
            let mut state = lock(&self.state);
            let mut here: HashSet<(String, Option<CookieSource>)> = state
                .entries
                .iter()
                .map(|entry| (entry.link.clone(), entry.cookie_source.clone()))
                .collect();
            let mut mirror_keys: HashSet<String> = state
                .entries
                .iter()
                .flat_map(|entry| {
                    std::iter::once(crate::mirrors::canonical_mirror_url(&entry.link)).chain(
                        entry
                            .mirrors
                            .iter()
                            .map(|mirror| crate::mirrors::canonical_mirror_url(&mirror.url)),
                    )
                })
                .filter(|key| !key.is_empty())
                .collect();
            let batch_id =
                (links.len() >= 2).then(|| NEXT_BATCH_ID.fetch_add(1, Ordering::Relaxed));
            let added_at = seconds_since_epoch();
            let mut new = Vec::new();
            let how = origin.described(start_when_read);
            for text in links {
                let Some(link) = metadata::normalize_link(text) else {
                    debug_log::write(
                        Area::Pending,
                        format_args!("{text} {how}, left out: not a link"),
                    );
                    continue;
                };
                if promote_removed {
                    self.store.forget_removed_url(&link)?;
                }
                let canon_link = crate::mirrors::canonical_mirror_url(&link);
                let already_mirror = !canon_link.is_empty() && mirror_keys.contains(&canon_link);
                if already_mirror || !here.insert((link.clone(), cookie_source.clone())) {
                    outcome.already_pending += 1;
                    if promote_removed
                        && let Some(existing) = state.entries.iter().find(|entry| {
                            (entry.link == link
                                || entry.mirrors.iter().any(|mirror| {
                                    crate::mirrors::canonical_mirror_url(&mirror.url) == canon_link
                                }))
                                && entry.cookie_source == cookie_source
                        })
                    {
                        self.store
                            .forget_removed_entries(std::slice::from_ref(existing))?;
                        promoted_existing = true;
                    }
                    debug_log::write(
                        Area::Pending,
                        format_args!("{link} {how}, left out: in Pending already"),
                    );
                    continue;
                }
                if !canon_link.is_empty() {
                    mirror_keys.insert(canon_link);
                }
                new.push(Entry {
                    id: 0,
                    link,
                    state: PendingState::Waiting,
                    fetched: None,
                    error: None,
                    preset_id: None,
                    folder: None,
                    rule_id: None,
                    start_when_read,
                    added_at,
                    origin,
                    password: None,
                    creator: None,
                    custom_name: None,
                    direct: None,
                    package_id,
                    cookie_source: cookie_source.clone(),
                    clear_removed_on_read: promote_removed,
                    mirrors: Vec::new(),
                    batch_id,
                    user_selected_mirror: false,
                });
            }
            self.store.insert_all(&mut new)?;
            outcome.added = new.len() as u32;
            for entry in &new {
                debug_log::write(
                    Area::Pending,
                    format_args!("#{} {} {how}", entry.id, entry.link),
                );
            }
            state.entries.append(&mut new);
        }
        if outcome.added > 0 {
            self.wake.notify_all();
        }
        if outcome.added > 0 || promoted_existing {
            self.notify();
        }
        Ok(outcome)
    }

    /// Wakes the pending-links reader so updated concurrency settings take effect at once.
    pub fn wake_reader(&self) {
        self.wake.notify_all();
    }

    /// Removes links, stopping any among them currently being read, and keeps them until the next removal so Undo
    /// can put them back (`restore_removed`). How many were removed.
    pub fn remove(&self, ids: &[i64]) -> Result<usize, DownloadError> {
        let count;
        {
            let mut state = lock(&self.state);
            for id in ids {
                if let Some(active) = state.reading.get(id) {
                    active.cancel.cancel();
                }
            }
            self.drop_prefetch_for(&mut state, ids);
            let _ = self.drop_load_more_for(&mut state, ids);
            for id in ids {
                self.store.delete(*id)?;
            }
            let (removed_entries, kept): (Vec<Entry>, Vec<Entry>) =
                std::mem::take(&mut state.entries)
                    .into_iter()
                    .partition(|entry| ids.contains(&entry.id));
            let removed_with_history: Vec<RemovedEntry> = removed_entries
                .into_iter()
                .map(|entry| {
                    let was_removed_before = self
                        .store
                        .is_removed(&entry.link, entry.fetched.as_ref().map(|f| &f.video))
                        .unwrap_or(false);
                    RemovedEntry {
                        entry,
                        was_removed_before,
                    }
                })
                .collect();
            let to_record: Vec<Entry> = removed_with_history
                .iter()
                .map(|item| item.entry.clone())
                .collect();
            self.store
                .record_removed(&to_record, seconds_since_epoch())?;
            let stale_removed: Vec<i64> = state
                .removed
                .iter()
                .filter(|item| !ids.contains(&item.entry.id))
                .map(|item| item.entry.id)
                .collect();
            state.entries = kept;
            state.removed = removed_with_history;
            if !stale_removed.is_empty() {
                for stale in &stale_removed {
                    state.direct_headers.remove(stale);
                }
                let _ = self.listings.forget_many(&stale_removed);
            }
            count = state.removed.len();
            for item in &state.removed {
                debug_log::write(
                    Area::Pending,
                    format_args!("#{} {} removed", item.entry.id, item.entry.link),
                );
            }
        }
        if let Some(previews) = crate::preview_thumbnails::previews() {
            for &id in ids {
                previews.cancel_listing(id);
            }
        }
        self.notify();
        Ok(count)
    }

    /// Undo for the last removal: puts its links back as they were, with their IDs, so they take their places again
    /// (the list is in the order of IDs), saved as before. A link being read when it was removed is read again. One
    /// whose address, or whose video once read, is here again by now stays out. How many came back; the first error
    /// is returned once every other link is back.
    pub fn restore_removed(&self) -> Result<usize, DownloadError> {
        let mut restored = 0;
        let mut first_error = None;
        let mut to_forget = Vec::new();
        {
            let mut state = lock(&self.state);
            for removed in std::mem::take(&mut state.removed) {
                let mut entry = removed.entry;
                if !removed.was_removed_before {
                    to_forget.push(entry.clone());
                }
                let here_again = state.entries.iter().any(|other| {
                    other.link == entry.link
                        || other
                            .fetched
                            .as_ref()
                            .zip(entry.fetched.as_ref())
                            .is_some_and(|(known, restoring)| {
                                same_video(&known.video, &restoring.video)
                            })
                });
                if here_again {
                    state.direct_headers.remove(&entry.id);
                    let _ = self.listings.forget(entry.id);
                    continue;
                }
                if entry.state == PendingState::Reading {
                    entry.state = PendingState::Waiting;
                }
                if let Err(error) = self.store.insert(&entry) {
                    first_error.get_or_insert(error);
                    continue;
                }
                debug_log::write(
                    Area::Pending,
                    format_args!("#{} {} put back by Undo", entry.id, entry.link),
                );
                // Its creator's picture may have been deleted with the link: kept again.
                if let (Some(creator), Some(pictures)) =
                    (&entry.creator, crate::creator_pictures::pictures())
                {
                    pictures.remember(creator);
                }
                if let Some(previews) = crate::preview_thumbnails::previews() {
                    if let Some(url) = entry
                        .fetched
                        .as_ref()
                        .and_then(|fetched| fetched.video.thumbnail_url.as_deref())
                    {
                        previews.cache_soon(url);
                    }
                    if let Some(url) = entry
                        .creator
                        .as_ref()
                        .and_then(|creator| creator.cover_url.as_deref())
                    {
                        previews.cache_soon(url);
                    }
                    if entry.state == PendingState::NeedsPicking
                        && let Some(url) = self
                            .listings
                            .summaries()
                            .ok()
                            .and_then(|mut all| all.remove(&entry.id))
                            .and_then(|summary| summary.thumbnail_url)
                    {
                        previews.cache_soon(&url);
                    }
                }
                let index = state.entries.partition_point(|other| other.id < entry.id);
                state.entries.insert(index, entry);
                restored += 1;
            }
            if !to_forget.is_empty()
                && let Err(error) = self.store.forget_removed_entries(&to_forget)
            {
                first_error.get_or_insert(error);
            }
        }
        if restored > 0 {
            self.wake.notify_all();
            self.notify();
        }
        first_error.map_or(Ok(restored), Err)
    }

    /// Number of remembered removed links (`TSUN-114`).
    pub fn removed_links_count(&self) -> Result<u32, DownloadError> {
        self.store.removed_links_count()
    }

    /// Clears all remembered removed links and notifies Pending if anything was cleared (`TSUN-114`).
    pub fn clear_removed_links(&self) -> Result<u32, DownloadError> {
        let cleared = self.store.clear_removed_links()?;
        if cleared > 0 {
            self.notify();
        }
        Ok(cleared)
    }

    /// Unlock, for a link that needs a password: it's read again with `password`, before the other links waiting to be
    /// read. A wrong one has it need a password again, saying so.
    pub fn unlock(&self, id: i64, password: Password) -> Result<(), DownloadError> {
        {
            let mut state = lock(&self.state);
            let entry = find(&mut state.entries, id)?;
            if entry.state != PendingState::NeedsPassword {
                return Err(DownloadError::WrongState);
            }
            entry.state = PendingState::Waiting;
            entry.error = None;
            entry.password = Some(password);
            self.store.update(entry)?;
            debug_log::write(
                Area::Pending,
                format_args!(
                    "#{id} {} unlocked with a password typed on its row",
                    entry.link
                ),
            );
        }
        self.wake.notify_all();
        self.notify();
        Ok(())
    }

    /// Reads a link that couldn't be read again, after a fix such as signing in.
    pub fn read_again(&self, id: i64) -> Result<(), DownloadError> {
        {
            let mut state = lock(&self.state);
            let entry = find(&mut state.entries, id)?;
            if entry.state != PendingState::Failed {
                return Err(DownloadError::WrongState);
            }
            entry.state = PendingState::Waiting;
            entry.error = None;
            self.store.update(entry)?;
            debug_log::write(
                Area::Pending,
                format_args!("#{id} {} to be read again (Try Again)", entry.link),
            );
        }
        self.wake.notify_all();
        self.notify();
        Ok(())
    }

    /// Reads again the links that waited for `browser` to be open for its sign-in (`PreviewError::BrowserClosed`).
    pub fn browser_connected(&self, browser: Option<&str>) {
        let waited: Vec<i64> = lock(&self.state)
            .entries
            .iter()
            .filter(|entry| entry.state == PendingState::Failed)
            .filter(|entry| {
                matches!(&entry.error, Some(PreviewError::BrowserClosed { browser: wanted })
                    if same_browser(Some(wanted), browser))
            })
            .map(|entry| entry.id)
            .collect();
        for id in waited {
            // Removed or read meanwhile otherwise.
            let _ = self.read_again(id);
        }
    }

    /// Folds an incoming video's URL (and any discovered mirrors) into a matching Pending entry instead of creating a
    /// duplicate row/preview. Returns `Some(FoldedMirror)` when a match was found and updated.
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
            let Some(entry) = state.entries.iter_mut().find(|entry| {
                if entry.state == PendingState::NeedsPicking {
                    return false;
                }
                if let Some(fetched) = &entry.fetched {
                    if same_video(&fetched.video, video) {
                        return !incoming_mirrors.is_empty();
                    }
                    if crate::mirrors::same_file_identity(&fetched.video, video) {
                        return true;
                    }
                }
                let entry_canon = crate::mirrors::canonical_mirror_url(&entry.link);
                incoming_keys.contains(&entry_canon)
                    || entry.mirrors.iter().any(|mirror| {
                        incoming_keys.contains(&crate::mirrors::canonical_mirror_url(&mirror.url))
                    })
            }) else {
                return Ok(None);
            };
            let before_len = entry.mirrors.len();
            let mut changed = false;
            if let Some(fetched) = &entry.fetched {
                changed |= crate::mirrors::ensure_mirror(
                    &mut entry.mirrors,
                    crate::mirrors::mirror_from_video(
                        &fetched.video,
                        crate::mirrors::MirrorStatus::Ready,
                    ),
                );
            } else if entry.state == PendingState::Failed
                && let Some(error) = &entry.error
            {
                let (status, kind) = crate::mirrors::status_from_preview_error(error);
                changed |= crate::mirrors::set_mirror_status(
                    &mut entry.mirrors,
                    &entry.link,
                    status,
                    Some(kind),
                );
            } else {
                changed |= crate::mirrors::ensure_mirror(
                    &mut entry.mirrors,
                    crate::mirrors::MirrorEntry {
                        url: crate::mirrors::sanitize_url_for_storage(&entry.link),
                        host_name: crate::mirrors::display_host_name(&entry.link, None),
                        status: crate::mirrors::MirrorStatus::Untried,
                        kind: crate::mirrors::MirrorKind::Mirror,
                        error_kind: None,
                        site: None,
                        video_id: None,
                        checksum: None,
                    },
                );
            }
            changed |= crate::mirrors::ensure_mirror(
                &mut entry.mirrors,
                crate::mirrors::mirror_from_video(video, crate::mirrors::MirrorStatus::Ready),
            );
            changed |= crate::mirrors::merge_mirrors(&mut entry.mirrors, incoming_mirrors);
            let promote = (entry.state == PendingState::Failed)
                || (!entry.user_selected_mirror
                    && entry.fetched.as_ref().is_some_and(|existing| {
                        crate::mirrors::host_rank(&video.url)
                            < crate::mirrors::host_rank(&existing.video.url)
                    }));
            if promote && entry.link != video.url {
                entry.link = crate::mirrors::sanitize_url_for_storage(&video.url);
                entry.state = PendingState::Ready;
                entry.fetched = Some(Fetched {
                    video: video.clone(),
                    missing_js_runtime: false,
                    mirrors: entry.mirrors.clone(),
                });
                entry.error = None;
                changed = true;
            }
            if !changed {
                return Ok(None);
            }
            self.store.update(entry)?;
            let added_new = entry.mirrors.len() > before_len
                || crate::mirrors::canonical_mirror_url(&entry.link) != incoming_canon;
            added_new.then(|| crate::mirrors::FoldedMirror {
                title: entry.fetched.as_ref().map_or_else(
                    || video.title.clone(),
                    |fetched| fetched.video.title.clone(),
                ),
                host_name: crate::mirrors::display_host_name(&video.url, Some(&video.site_name)),
                target: crate::mirrors::FoldTarget::Pending,
                target_id: entry.id,
            })
        };
        if folded.is_some() {
            self.notify();
        }
        Ok(folded)
    }

    /// Switches a Pending link to `mirror_url`, marks the user's explicit selection, and re-reads it immediately.
    pub fn switch_mirror(&self, id: i64, mirror_url: &str) -> Result<(), DownloadError> {
        let target_canon = crate::mirrors::canonical_mirror_url(mirror_url);
        {
            let mut state = lock(&self.state);
            if let Some(active) = state.reading.get(&id) {
                active.cancel.cancel();
            }
            let entry = find(&mut state.entries, id)?;
            let target = entry
                .mirrors
                .iter()
                .find(|mirror| {
                    mirror.kind == crate::mirrors::MirrorKind::Mirror
                        && crate::mirrors::canonical_mirror_url(&mirror.url) == target_canon
                })
                .cloned()
                .ok_or(DownloadError::NotFound)?;
            if entry.state == PendingState::Failed
                && let Some(error) = &entry.error
            {
                let (status, kind) = crate::mirrors::status_from_preview_error(error);
                crate::mirrors::set_mirror_status(
                    &mut entry.mirrors,
                    &entry.link,
                    status,
                    Some(kind),
                );
            } else if let Some(fetched) = &entry.fetched {
                crate::mirrors::ensure_mirror(
                    &mut entry.mirrors,
                    crate::mirrors::mirror_from_video(
                        &fetched.video,
                        crate::mirrors::MirrorStatus::Ready,
                    ),
                );
            }
            entry.link = target.url;
            entry.user_selected_mirror = true;
            entry.state = PendingState::Waiting;
            entry.fetched = None;
            entry.error = None;
            self.store.update(entry)?;
        }
        self.wake.notify_all();
        self.notify();
        Ok(())
    }

    /// Switches a Pending link to the next highest-ranked untried (or ready) alternate mirror.
    pub fn try_next_mirror(&self, id: i64) -> Result<(), DownloadError> {
        let next_url = {
            let state = lock(&self.state);
            let entry = state
                .entries
                .iter()
                .find(|entry| entry.id == id)
                .ok_or(DownloadError::NotFound)?;
            crate::mirrors::next_untried_mirror(&entry.mirrors, &entry.link)
                .map(|mirror| mirror.url.clone())
                .ok_or(DownloadError::NotFound)?
        };
        self.switch_mirror(id, &next_url)
    }

    /// A link that needs picking was dealt with in the preview card's picker: what was picked from it joined the queue,
    /// or it's watched now. It leaves, not kept for Undo, since the picker has done what it was waiting for. A link
    /// that's gone or in another state is left alone.
    pub fn picked(&self, id: i64) -> Result<(), DownloadError> {
        self.leave(id, PendingState::NeedsPicking)
    }

    /// A page nothing downloads from was looked at, and what was picked from it added (`add_page_files`): its own link
    /// leaves, as a listing's does.
    pub fn page_looked_at(&self, id: i64) -> Result<(), DownloadError> {
        self.leave(id, PendingState::Failed)
    }

    fn leave(&self, id: i64, while_in: PendingState) -> Result<(), DownloadError> {
        {
            let mut state = lock(&self.state);
            let Some(index) = state
                .entries
                .iter()
                .position(|entry| entry.id == id && entry.state == while_in)
            else {
                return Ok(());
            };
            self.drop_prefetch_for(&mut state, &[id]);
            let _ = self.drop_load_more_for(&mut state, &[id]);
            self.store.delete(id)?;
            let _ = self.listings.forget(id);
            let entry = state.entries.remove(index);
            debug_log::write(
                Area::Pending,
                format_args!("#{id} {} picked from, leaves Pending", entry.link),
            );
        }
        if let Some(previews) = crate::preview_thumbnails::previews() {
            previews.cancel_listing(id);
        }
        self.notify();
        Ok(())
    }

    /// Picks which files of a read post the link downloads, by their number (`PostFile::picked`). Any number the post
    /// doesn't have is ignored.
    pub fn set_post_files(&self, id: i64, picked: &[u32]) -> Result<(), DownloadError> {
        {
            let mut state = lock(&self.state);
            let entry = find(&mut state.entries, id)?;
            let video = entry
                .fetched
                .as_mut()
                .map(|fetched| &mut fetched.video)
                .filter(|video| !video.post_files.is_empty())
                .ok_or(DownloadError::WrongState)?;
            for file in &mut video.post_files {
                file.picked = picked.contains(&file.number);
            }
            self.store.update(entry)?;
        }
        self.notify();
        Ok(())
    }

    /// Picks which files of a read shared folder the link downloads, by their place in its list
    /// (`VideoInfo::shared_files`, from 0). Any place the list doesn't have is ignored.
    pub fn set_shared_files(&self, id: i64, picked: &[u32]) -> Result<(), DownloadError> {
        {
            let mut state = lock(&self.state);
            let entry = find(&mut state.entries, id)?;
            let video = entry
                .fetched
                .as_mut()
                .map(|fetched| &mut fetched.video)
                .filter(|video| {
                    !video.shared_files.is_empty()
                        && video
                            .direct
                            .as_ref()
                            .and_then(|direct| direct.remote_archive_selectable)
                            .unwrap_or(true)
                })
                .ok_or(DownloadError::WrongState)?;
            let picked: HashSet<u32> = picked.iter().copied().collect();
            for (index, file) in video.shared_files.iter_mut().enumerate() {
                file.picked = u32::try_from(index).is_ok_and(|index| picked.contains(&index));
            }
            self.store.update(entry)?;
        }
        self.notify();
        Ok(())
    }

    /// Manually inspects a Ready direct HTTP `.zip` pending link via HTTP `Range` requests, populating `shared_files`
    /// with History left-out ticks applied, or clearing `remote_zip_inspectable` on permanent fallback (`TSUN-130`).
    pub fn inspect_remote_zip(
        &self,
        id: i64,
    ) -> Result<crate::remote_zip::RemoteZipInspectOutcome, DownloadError> {
        let (mut video, cookie_source) = {
            let state = lock(&self.state);
            let entry = state
                .entries
                .iter()
                .find(|entry| entry.id == id)
                .ok_or(DownloadError::NotFound)?;
            if entry.state != PendingState::Ready {
                return Err(DownloadError::WrongState);
            }
            let Some(fetched) = entry.fetched.as_ref() else {
                return Err(DownloadError::WrongState);
            };
            let direct = fetched
                .video
                .direct
                .as_ref()
                .ok_or(DownloadError::WrongState)?;
            if direct.remote_zip_inspected && !fetched.video.shared_files.is_empty() {
                return Ok(crate::remote_zip::RemoteZipInspectOutcome::Inspected {
                    video: Box::new(fetched.video.clone()),
                });
            }
            if !direct.remote_zip_inspectable {
                return Err(DownloadError::WrongState);
            }
            (fetched.video.clone(), entry.cookie_source.clone())
        };

        let cookie_header = cookie_source.as_ref().and_then(|source| {
            browsers::firefox_cookie_header_for_source(&video.url, None, Some(source))
        });
        let outcome = crate::remote_zip::inspect_video(
            &mut video,
            cookie_header.as_deref(),
            &CancelToken::new(),
        )
        .map_err(|error| DownloadError::YtDlp { error })?;

        let final_outcome = {
            let mut state = lock(&self.state);
            let entry = find(&mut state.entries, id)?;
            let Some(fetched) = entry.fetched.as_mut() else {
                return Err(DownloadError::WrongState);
            };
            match outcome {
                crate::remote_zip::RemoteZipInspectOutcome::Inspected { mut video } => {
                    let selectable = video
                        .direct
                        .as_ref()
                        .and_then(|direct| direct.remote_archive_selectable)
                        .unwrap_or(true);
                    if selectable
                        && let Ok(Some(left_out)) = self.history.left_out_shared_files(&video)
                    {
                        let left_out: HashSet<u32> = left_out.into_iter().collect();
                        for (index, file) in video.shared_files.iter_mut().enumerate() {
                            file.picked =
                                u32::try_from(index).is_ok_and(|index| left_out.contains(&index));
                        }
                    }
                    fetched.video = (*video).clone();
                    self.store.update(entry)?;
                    crate::remote_zip::RemoteZipInspectOutcome::Inspected { video }
                }
                crate::remote_zip::RemoteZipInspectOutcome::Fallback { reason } => {
                    if reason.is_permanent()
                        && let Some(direct) = &mut fetched.video.direct
                    {
                        direct.remote_zip_inspectable = false;
                        self.store.update(entry)?;
                    }
                    crate::remote_zip::RemoteZipInspectOutcome::Fallback { reason }
                }
            }
        };
        self.notify();
        Ok(final_outcome)
    }

    /// What was read, with a post or a shared folder downloaded before ticking only the files left out then
    /// (`History::left_out_files`, `left_out_shared_files`), as the preview card ticks them.
    fn with_left_out_ticked(&self, mut fetched: Fetched) -> Fetched {
        if let Ok(Some(left_out)) = self.history.left_out_files(&fetched.video) {
            for file in &mut fetched.video.post_files {
                file.picked = left_out.contains(&file.number);
            }
        }
        let selectable = fetched
            .video
            .direct
            .as_ref()
            .and_then(|direct| direct.remote_archive_selectable)
            .unwrap_or(true);
        if selectable && let Ok(Some(left_out)) = self.history.left_out_shared_files(&fetched.video)
        {
            let left_out: HashSet<u32> = left_out.into_iter().collect();
            for (index, file) in fetched.video.shared_files.iter_mut().enumerate() {
                file.picked = u32::try_from(index).is_ok_and(|index| left_out.contains(&index));
            }
        }
        fetched
    }

    /// Picks the preset for one link, or `None` for the one picked for them all.
    pub fn set_preset(&self, id: i64, preset_id: Option<String>) -> Result<(), DownloadError> {
        let preset_id = normalize_id(preset_id);
        {
            let mut state = lock(&self.state);
            let entry = find(&mut state.entries, id)?;
            entry.preset_id = preset_id;
            self.store.update(entry)?;
        }
        self.notify();
        Ok(())
    }

    /// Picks one link's folder, or `None` for the one the rules give. Picking a concrete folder detaches it from any
    /// package.
    pub fn set_folder(&self, id: i64, folder: Option<String>) -> Result<(), DownloadError> {
        let folder = self.normalize_folder(folder);
        {
            let mut state = lock(&self.state);
            let entry = find(&mut state.entries, id)?;
            entry.folder = folder;
            if entry.folder.is_some() {
                entry.package_id = None;
            }
            self.store.update(entry)?;
        }
        self.notify();
        Ok(())
    }

    /// Picks the unified browser cookie source for one link, or `None` to follow Rules / Settings. Returns `true` when changed.
    pub fn set_cookie_source(
        &self,
        id: i64,
        cookie_source: Option<CookieSource>,
    ) -> Result<bool, DownloadError> {
        let cookie_source = cookie_source.and_then(CookieSource::normalized);
        let changed = {
            let mut state = lock(&self.state);
            let changed = {
                let entry = find(&mut state.entries, id)?;
                if entry.cookie_source == cookie_source {
                    false
                } else {
                    entry.cookie_source = cookie_source;
                    self.store.update(entry)?;
                    true
                }
            };
            if changed {
                self.drop_prefetch_for(&mut state, &[id]);
                let _ = self.drop_load_more_for(&mut state, &[id]);
            }
            changed
        };
        if changed {
            if let Some(previews) = crate::preview_thumbnails::previews() {
                previews.cancel_listing(id);
            }
            self.notify();
        }
        Ok(changed)
    }

    /// Returns the stored `CookieSource` override for `id`, if it exists.
    pub fn cookie_source_of(&self, id: i64) -> Option<CookieSource> {
        let state = lock(&self.state);
        state
            .entries
            .iter()
            .find(|entry| entry.id == id)
            .and_then(|entry| entry.cookie_source.clone())
    }

    /// Returns the manually picked `rule_id` for `id`, if any.
    pub fn rule_id_of(&self, id: i64) -> Option<String> {
        let state = lock(&self.state);
        state
            .entries
            .iter()
            .find(|entry| entry.id == id)
            .and_then(|entry| entry.rule_id.clone())
    }

    /// Assigns `package_id` (or removes from any package when `None`) for every eligible link in `ids`.
    /// Assigning a package clears custom `folder` while preserving `rule_id`. Skips `NeedsPicking` and queued links.
    pub fn set_packages(
        &self,
        ids: &[i64],
        package_id: Option<i64>,
    ) -> Result<usize, DownloadError> {
        if let Some(pkg_id) = package_id {
            self.packages.get(pkg_id)?.ok_or(PackageError::NotFound)?;
            self.packages.touch(pkg_id)?;
        }
        let id_set: HashSet<i64> = ids.iter().copied().collect();
        let updated = {
            let mut state = lock(&self.state);
            let eligible_indices: Vec<usize> = state
                .entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| {
                    id_set.contains(&entry.id) && self.accepts_rule_or_folder(entry)
                })
                .map(|(index, _)| index)
                .collect();
            if eligible_indices.is_empty() {
                return Ok(0);
            }
            let eligible_ids: Vec<i64> = eligible_indices
                .iter()
                .map(|&index| state.entries[index].id)
                .collect();
            self.store.set_packages(&eligible_ids, package_id)?;
            for index in eligible_indices {
                state.entries[index].package_id = package_id;
                if package_id.is_some() {
                    state.entries[index].folder = None;
                }
            }
            eligible_ids.len()
        };
        self.notify();
        Ok(updated)
    }

    /// Detaches all pending links from `package_id` (used by Dissolve Package).
    pub fn dissolve_package(&self, package_id: i64) -> Result<usize, DownloadError> {
        let detached = {
            let mut state = lock(&self.state);
            let mut count = 0;
            for entry in &mut state.entries {
                if entry.package_id == Some(package_id) {
                    entry.package_id = None;
                    count += 1;
                }
            }
            if count > 0 {
                self.store.clear_package(package_id)?;
            }
            count
        };
        if detached > 0 {
            self.notify();
        }
        Ok(detached)
    }

    /// Notifies Pending listeners when a package is edited and returns how many pending links belong to it.
    pub fn package_updated(&self, package_id: i64) -> u32 {
        let count = lock(&self.state)
            .entries
            .iter()
            .filter(|entry| entry.package_id == Some(package_id))
            .count() as u32;
        if count > 0 {
            self.notify();
        }
        count
    }

    /// Picks the rule that decides, before any other, everything it sets for one link (its folder, preset and file
    /// name), by its ID, or `None` for the rules as usual.
    pub fn set_rule(&self, id: i64, rule_id: Option<String>) -> Result<(), DownloadError> {
        let rule_id = normalize_id(rule_id);
        {
            let mut state = lock(&self.state);
            let entry = find(&mut state.entries, id)?;
            entry.rule_id = rule_id;
            self.store.update(entry)?;
        }
        self.notify();
        Ok(())
    }

    /// Picks the rule for every eligible link in `ids` atomically, emitting a single change notice.
    /// Skips `NeedsPicking`, queued, and missing links; returns how many links were updated.
    pub fn set_rules(&self, ids: &[i64], rule_id: Option<String>) -> Result<usize, DownloadError> {
        let rule_id = normalize_id(rule_id);
        let id_set: HashSet<i64> = ids.iter().copied().collect();
        let updated = {
            let mut state = lock(&self.state);
            let eligible_indices: Vec<usize> = state
                .entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| {
                    id_set.contains(&entry.id) && self.accepts_rule_or_folder(entry)
                })
                .map(|(index, _)| index)
                .collect();
            if eligible_indices.is_empty() {
                return Ok(0);
            }
            let eligible_ids: Vec<i64> = eligible_indices
                .iter()
                .map(|&index| state.entries[index].id)
                .collect();
            self.store.set_rules(&eligible_ids, rule_id.as_deref())?;
            for index in eligible_indices {
                state.entries[index].rule_id.clone_from(&rule_id);
            }
            eligible_ids.len()
        };
        self.notify();
        Ok(updated)
    }

    /// Picks the folder for every eligible link in `ids` atomically, emitting a single change notice.
    /// Skips `NeedsPicking`, queued, and missing links; returns how many links were updated.
    pub fn set_folders(&self, ids: &[i64], folder: Option<String>) -> Result<usize, DownloadError> {
        let folder = self.normalize_folder(folder);
        let id_set: HashSet<i64> = ids.iter().copied().collect();
        let updated = {
            let mut state = lock(&self.state);
            let eligible_indices: Vec<usize> = state
                .entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| {
                    id_set.contains(&entry.id) && self.accepts_rule_or_folder(entry)
                })
                .map(|(index, _)| index)
                .collect();
            if eligible_indices.is_empty() {
                return Ok(0);
            }
            let eligible_ids: Vec<i64> = eligible_indices
                .iter()
                .map(|&index| state.entries[index].id)
                .collect();
            self.store.set_folders(&eligible_ids, folder.as_deref())?;
            for index in eligible_indices {
                state.entries[index].folder.clone_from(&folder);
                if folder.is_some() {
                    state.entries[index].package_id = None;
                }
            }
            eligible_ids.len()
        };
        self.notify();
        Ok(updated)
    }

    /// Picks the preset for every eligible video link in `ids` atomically, emitting a single change notice.
    /// Skips posts, shared-file links, unread/failed/password/NeedsPicking, queued, and missing links;
    /// returns how many links were updated.
    pub fn set_presets(
        &self,
        ids: &[i64],
        preset_id: Option<String>,
    ) -> Result<usize, DownloadError> {
        let preset_id = normalize_id(preset_id);
        let id_set: HashSet<i64> = ids.iter().copied().collect();
        let updated = {
            let mut state = lock(&self.state);
            let eligible_indices: Vec<usize> = state
                .entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| id_set.contains(&entry.id) && self.accepts_preset(entry))
                .map(|(index, _)| index)
                .collect();
            if eligible_indices.is_empty() {
                return Ok(0);
            }
            let eligible_ids: Vec<i64> = eligible_indices
                .iter()
                .map(|&index| state.entries[index].id)
                .collect();
            self.store
                .set_presets(&eligible_ids, preset_id.as_deref())?;
            for index in eligible_indices {
                state.entries[index].preset_id.clone_from(&preset_id);
            }
            eligible_ids.len()
        };
        self.notify();
        Ok(updated)
    }

    /// Gives the links to a file still named after its link the name a browser shows for it (`page_names`).
    pub fn name_file(&self, named: &NamedFile) {
        let mut renamed = false;
        {
            let mut state = lock(&self.state);
            for entry in &mut state.entries {
                let Some(video) = entry
                    .fetched
                    .as_mut()
                    .map(|fetched| &mut fetched.video)
                    .filter(|video| named.names(video))
                else {
                    continue;
                };
                video.title.clone_from(&named.name);
                // Kept for this run either way: the next read of the link finds the name again.
                let _ = self.store.update(entry);
                renamed = true;
            }
        }
        if renamed {
            self.notify();
        }
    }

    /// Sets or clears (`None`) a custom file/folder name for a Pending link before it starts.
    pub fn rename(&self, id: i64, name: Option<String>) -> Result<(), DownloadError> {
        let valid = match name {
            Some(raw) => Some(
                crate::rename::validate_name(&raw)
                    .map_err(|detail| DownloadError::InvalidName { detail })?,
            ),
            None => None,
        };
        {
            let mut state = lock(&self.state);
            let entry = state
                .entries
                .iter_mut()
                .find(|entry| entry.id == id)
                .ok_or(DownloadError::NotFound)?;
            if entry.state == PendingState::NeedsPicking {
                return Err(DownloadError::WrongState);
            }
            self.store.set_custom_name(id, valid.as_deref())?;
            entry.custom_name = valid;
        }
        self.notify();
        Ok(())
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
                    let downloads = self.settings.get().downloads.resolved_folder();
                    downloads.join(path).display().to_string()
                }
            })
    }

    fn is_in_queue(&self, entry: &Entry) -> bool {
        entry.fetched.as_ref().is_some_and(|fetched| {
            self.queue
                .contains(&fetched.video.site, &fetched.video.video_id)
        })
    }

    fn accepts_rule_or_folder(&self, entry: &Entry) -> bool {
        entry.state != PendingState::NeedsPicking && !self.is_in_queue(entry)
    }

    fn accepts_preset(&self, entry: &Entry) -> bool {
        entry.state != PendingState::NeedsPicking
            && entry.direct.is_none()
            && entry.fetched.as_ref().is_some_and(|fetched| {
                fetched.video.post.is_none()
                    && fetched.video.files.is_none()
                    && !self
                        .queue
                        .contains(&fetched.video.site, &fetched.video.video_id)
            })
    }

    /// Starts links. One that was read joins the download queue now, with its own preset, else the one a rule picks,
    /// else `preset_id`, and leaves the pending links; one not read yet joins once it's read, unless it turns out to be
    /// downloaded already, with the preset a rule picks then, else `preset_id`. One that couldn't be read stays. A
    /// video downloaded before with the same preset replaces its file, as Download Again does once the user confirms
    /// it (the UI asks first). The first error is returned once every other link has been started.
    pub fn start(&self, ids: &[i64], preset_id: &str) -> Result<(), DownloadError> {
        let mut first_error = None;
        {
            let mut state = lock(&self.state);
            let mut started = Vec::new();
            let mut forget_entries = Vec::new();
            let Contents {
                entries,
                direct_headers,
                ..
            } = &mut *state;
            for entry in entries.iter_mut().filter(|entry| ids.contains(&entry.id)) {
                match entry.state {
                    PendingState::Ready => {
                        let headers = direct_headers.get(&entry.id).cloned().unwrap_or_default();
                        match self.enqueue(
                            entry,
                            entry.preset_id.as_deref(),
                            Some(preset_id),
                            headers,
                        ) {
                            Ok(()) => {
                                started.push(entry.id);
                                forget_entries.push(entry.clone());
                            }
                            Err(error) => {
                                first_error.get_or_insert(error);
                            }
                        }
                    }
                    PendingState::Waiting | PendingState::Reading => {
                        debug_log::write(
                            Area::Pending,
                            format_args!("#{} {} started, starts once read", entry.id, entry.link),
                        );
                        entry.start_when_read = StartWhenRead::Yes;
                        entry.preset_id.get_or_insert_with(|| preset_id.to_owned());
                        forget_entries.push(entry.clone());
                        if let Err(error) = self.store.update(entry) {
                            first_error.get_or_insert(error);
                        }
                    }
                    PendingState::Failed
                    | PendingState::NeedsPassword
                    | PendingState::NeedsPicking => {}
                }
            }
            if !forget_entries.is_empty()
                && let Err(error) = self.store.forget_removed_entries(&forget_entries)
            {
                first_error.get_or_insert(error);
            }
            for id in &started {
                direct_headers.remove(id);
                if let Err(error) = self.store.delete(*id) {
                    first_error.get_or_insert(error);
                }
            }
            entries.retain(|entry| !started.contains(&entry.id));
        }
        self.notify();
        first_error.map_or(Ok(()), Err)
    }

    /// Starts one ready video link using a one-off `QualitySelection` (`TSUN-113`), inheriting non-format defaults from
    /// `entry.preset_id`, a matching rule's preset, `preset_id`, or the default preset.
    pub fn start_with_quality(
        &self,
        id: i64,
        preset_id: &str,
        quality: crate::formats::QualitySelection,
    ) -> Result<(), DownloadError> {
        {
            let mut state = lock(&self.state);
            let Contents {
                entries,
                direct_headers,
                ..
            } = &mut *state;
            let index = entries
                .iter()
                .position(|entry| entry.id == id)
                .ok_or(DownloadError::NotFound)?;
            let entry = &entries[index];
            if entry.state != PendingState::Ready || entry.direct.is_some() {
                return Err(DownloadError::WrongState);
            }
            let headers = direct_headers.get(&id).cloned().unwrap_or_default();
            let video = entry
                .fetched
                .as_ref()
                .map(|fetched| fetched.video.clone())
                .ok_or(DownloadError::WrongState)?;
            if video.post.is_some() || video.files.is_some() {
                return Err(DownloadError::WrongState);
            }
            let base = self.start_preset(
                &renamed(&video, entry.custom_name.as_deref()),
                entry.preset_id.as_deref(),
                entry.rule_id.as_deref(),
                Some(preset_id),
            );
            let custom_preset = quality
                .to_one_off_preset(base.as_ref())
                .map_err(|error| DownloadError::Preset { error })?;
            let overwrite = self
                .history
                .last_download_for_video(&video, &entry.mirrors)
                .ok()
                .flatten()
                .is_some_and(|last| last.preset == custom_preset.name);
            let options = crate::downloads::QueueAddOptions {
                folder: entry.folder.clone(),
                rule_id: entry.rule_id.clone(),
                password: entry.password.clone(),
                source: None,
                custom_name: entry.custom_name.clone(),
                package_id: entry.package_id,
                cookie_source: entry.cookie_source.clone(),
                headers,
                custom_preset: Some(custom_preset),
                mirrors: entry.mirrors.clone(),
                clip_range: quality.clip_range,
                exact_cut: quality.exact_cut,
            };
            match self
                .queue
                .add_video_with(video, preset_id, overwrite, options)
            {
                Ok(item) => {
                    debug_log::write(
                        Area::Pending,
                        format_args!(
                            "#{} {} sent to Downloads as #{} (custom quality)",
                            entry.id, entry.link, item.id
                        ),
                    );
                }
                Err(DownloadError::AlreadyQueued) => {}
                Err(error) => return Err(error),
            }
            let removed = entries.remove(index);
            direct_headers.remove(&id);
            self.store.forget_removed_entries(&[removed])?;
            self.store.delete(id)?;
        }
        self.notify();
        Ok(())
    }

    /// Adds a link that was read to the download queue, with its folder and rule: a direct browser download goes to
    /// `direct_runner`, a post or a file host's link as it is, and a video with the preset `start_preset` gives. A
    /// video already in the queue counts as started.
    fn enqueue(
        &self,
        entry: &Entry,
        chosen: Option<&str>,
        otherwise: Option<&str>,
        headers: Vec<SentHeader>,
    ) -> Result<(), DownloadError> {
        let video = entry
            .fetched
            .as_ref()
            .map(|fetched| fetched.video.clone())
            .ok_or(DownloadError::WrongState)?;
        let folder = entry.folder.clone();
        let rule_id = entry.rule_id.clone();
        let password = entry.password.clone();
        let custom_name = entry.custom_name.clone();
        let package_id = entry.package_id;
        let cookie_source = entry.cookie_source.clone();
        let options = crate::downloads::QueueAddOptions {
            folder,
            rule_id,
            password,
            source: None,
            custom_name,
            package_id,
            cookie_source,
            headers,
            custom_preset: None,
            mirrors: entry.mirrors.clone(),
            clip_range: None,
            exact_cut: false,
        };
        let added = if let Some(direct) = entry.direct.clone() {
            self.queue.add_direct_with(video, direct, options)
        } else if video.post.is_some() || video.files.is_some() {
            self.queue.add_post_with(video, options)
        } else {
            let preset = self
                .start_preset(
                    &renamed(&video, entry.custom_name.as_deref()),
                    chosen,
                    options.rule_id.as_deref(),
                    otherwise,
                )
                .ok_or(DownloadError::Preset {
                    error: PresetError::NotFound,
                })?;
            let overwrite = self
                .history
                .last_download_for_video(&video, &entry.mirrors)
                .ok()
                .flatten()
                .is_some_and(|last| last.preset == preset.name);
            self.queue
                .add_video_with(video, &preset.id, overwrite, options)
        };
        match added {
            Ok(item) => {
                debug_log::write(
                    Area::Pending,
                    format_args!(
                        "#{} {} sent to Downloads as #{}",
                        entry.id, entry.link, item.id
                    ),
                );
                Ok(())
            }
            Err(DownloadError::AlreadyQueued) => {
                debug_log::write(
                    Area::Pending,
                    format_args!("#{} {} in Downloads already", entry.id, entry.link),
                );
                Ok(())
            }
            Err(error) => {
                debug_log::write(
                    Area::Pending,
                    format_args!(
                        "#{} {} couldn't go to Downloads: {}",
                        entry.id,
                        entry.link,
                        debug_log::described(&error)
                    ),
                );
                Err(error)
            }
        }
    }

    /// The preset a video starts with: `chosen` for it, else the one the rule `picked` for it or another rule picks,
    /// else `otherwise`, else the default one, each only if it still exists.
    fn start_preset(
        &self,
        video: &VideoInfo,
        chosen: Option<&str>,
        picked: Option<&str>,
        otherwise: Option<&str>,
    ) -> Option<Preset> {
        let rules = self.settings.get().rules.list;
        let by_rule =
            rules::start_preset(&rules, video, picked, |id| self.presets.get(id).is_some());
        [
            chosen,
            by_rule.as_ref().map(|pick| pick.preset_id.as_str()),
            otherwise,
        ]
        .into_iter()
        .flatten()
        .find_map(|id| self.presets.get(id))
        .or_else(|| self.presets.get(&self.presets.overview().default_id))
    }

    /// Whether a copied or sent link starts once read: what the last rule that says so for it gives, else Settings.
    /// A video counts with the preset it would start with, and `Ask Every Time` always waits for manual quality choice.
    fn downloads_right_away(&self, entry: &Entry, video: &VideoInfo) -> bool {
        let settings = self.settings.get();
        let preset = (video.post.is_none() && video.files.is_none())
            .then(|| {
                self.start_preset(
                    video,
                    None,
                    entry.rule_id.as_deref(),
                    entry.preset_id.as_deref(),
                )
            })
            .flatten();
        if preset.as_ref().is_some_and(Preset::is_ask) {
            return false;
        }
        let subject = RuleSubject {
            video,
            preset: preset.as_ref(),
            file_types: &settings.file_types,
            known_size: None,
        };
        rules::download_right_away(&settings.rules.list, &subject)
            .unwrap_or(settings.adding.download_right_away)
    }

    fn max_concurrent_reads(&self) -> usize {
        self.settings
            .get()
            .downloads
            .most_at_once()
            .clamp(1, crate::downloads::MAX_AT_ONCE as usize)
    }

    /// Picks up to `max_concurrent_reads` background load-more jobs, links, or background profile pre-fetches from
    /// distinct idle sites, skipping paced sites whose pause is still running, sites holding back after "too many
    /// requests", and automatic pre-fetches while downloads are paused (`Pause Everything`). Marks them
    /// `Loading` / `Reading` / `Fetching` together.
    fn next_batch_to_read(&self) -> (Vec<Turn>, Vec<PrefetchTurn>, Vec<LoadMoreTurn>) {
        let limit = self.max_concurrent_reads();
        let downloads_paused = self.settings.get().paused.downloads;
        let now = Instant::now();
        let mut turns = Vec::new();
        let mut prefetches = Vec::new();
        let mut load_mores = Vec::new();
        {
            let mut state = lock(&self.state);
            while state.reading.len() + state.prefetching.len() + state.loading_more.len() < limit {
                if let Some(turn) = next_load_more(&mut state, now, |link| self.site_waits(link)) {
                    load_mores.push(turn);
                    continue;
                }
                if let Some(index) = readable(&state, now, |link| self.site_waits(link)) {
                    let entry = &mut state.entries[index];
                    entry.state = PendingState::Reading;
                    let typed = entry.password.is_some();
                    let password = entry
                        .password
                        .clone()
                        .or_else(|| self.history.password_for_link(&entry.link).ok().flatten());
                    let cancel = CancelToken::new();
                    let site = site_key(&entry.link);
                    let turn = Turn {
                        id: entry.id,
                        link: entry.link.clone(),
                        origin: entry.origin,
                        password,
                        typed,
                        cookie_source: entry.cookie_source.clone(),
                        rule_id: entry.rule_id.clone(),
                        cancel: cancel.clone(),
                    };
                    state.reading.insert(turn.id, ActiveRead { site, cancel });
                    turns.push(turn);
                    continue;
                }
                if let Some(turn) = next_prefetch(&mut state, now, downloads_paused, |link| {
                    self.site_waits(link)
                }) {
                    prefetches.push(turn);
                    continue;
                }
                break;
            }
        }
        if !turns.is_empty() || !prefetches.is_empty() || !load_mores.is_empty() {
            self.notify();
        }
        (turns, prefetches, load_mores)
    }

    /// Waits until a read, load-more, or pre-fetch slot is free for an eligible item: one is added or queued, one
    /// finishes, a paced site's pause ends, or a second goes by.
    fn wait_for_work(&self) {
        let limit = self.max_concurrent_reads();
        let downloads_paused = self.settings.get().paused.downloads;
        let state = lock(&self.state);
        let now = Instant::now();
        if state.reading.len() + state.prefetching.len() + state.loading_more.len() < limit
            && (has_ready_load_more(&state, now, |link| self.site_waits(link))
                || readable(&state, now, |link| self.site_waits(link)).is_some()
                || has_ready_prefetch(&state, now, downloads_paused, |link| self.site_waits(link)))
        {
            return;
        }
        let wait = state
            .paced_until
            .values()
            .filter(|until| **until > now)
            .map(|until| *until - now)
            .fold(IDLE_WAIT, Duration::min);
        drop(
            self.wake
                .wait_timeout(state, wait)
                .unwrap_or_else(PoisonError::into_inner),
        );
    }

    /// Reads a link and keeps what was found. A link on a paced site makes the next one wait. A link to a video
    /// that another link here already found is dropped, and one started before it was read goes to the queue. A
    /// copied link also leaves when there's nothing to download or the history or the queue has it, and starts once
    /// read with Download Right Away on. A channel, playlist or account needs picking, whatever its origin, and
    /// never starts; a second link to one here already is dropped. A site that answers "too many requests" waits
    /// (`DownloadQueue::slow_down`), and its links are read again once the wait ends. A link that needs a password is
    /// tried with the ones Tsundoku knows before it asks (`passwords::read_trying`); one that opens it is kept for
    /// its site's next links while Save Past Passwords is on.
    fn read(&self, turn: &Turn) {
        struct FinishRead<'a> {
            links: &'a PendingLinks,
            id: i64,
        }
        impl Drop for FinishRead<'_> {
            fn drop(&mut self) {
                {
                    let mut state = lock(&self.links.state);
                    state.reading.remove(&self.id);
                }
                self.links.wake.notify_all();
            }
        }
        let _finish = FinishRead {
            links: self,
            id: turn.id,
        };

        let started = Instant::now();
        debug_log::write(
            Area::Pending,
            format_args!(
                "#{} {} reading{}",
                turn.id,
                turn.link,
                if turn.origin == LinkOrigin::Added {
                    ""
                } else {
                    " (only on sites the tools know, as for a link not added in the window)"
                }
            ),
        );
        let discovered_mirrors: Mutex<Vec<crate::mirrors::MirrorEntry>> = Mutex::new(Vec::new());
        let (read, creator) = crate::creator_pictures::noting(|| {
            passwords::read_trying(
                turn.password.clone(),
                turn.typed,
                || self.queue.passwords().for_link(&turn.link),
                &turn.cancel,
                |password| {
                    let (result, mirrors) = self.reader.read_with_mirrors(
                        &turn.link,
                        turn.origin == LinkOrigin::Added,
                        password,
                        turn.cookie_source.as_ref(),
                        turn.rule_id.as_deref(),
                        &turn.cancel,
                    );
                    if !mirrors.is_empty() {
                        *lock(&discovered_mirrors) = mirrors;
                    }
                    result
                },
            )
        });
        let discovered_mirrors = discovered_mirrors.into_inner().unwrap_or_default();
        let (outcome, opened) = match read {
            Ok((fetched, opened)) => (Ok(fetched), opened),
            Err(error) => (Err(error), None),
        };
        if let Some(password) = &opened {
            self.queue.passwords().remember(&turn.link, password);
        }
        let elapsed = debug_log::format_elapsed(started.elapsed());
        match &outcome {
            Ok(fetched) => debug_log::write(
                Area::Pending,
                format_args!(
                    "#{} read in {elapsed}: {}{}",
                    turn.id,
                    debug_log::described_video(&fetched.video),
                    if opened.is_some() {
                        ", opened with a password Tsundoku knows"
                    } else {
                        ""
                    }
                ),
            ),
            Err(error) => debug_log::write(
                Area::Pending,
                format_args!(
                    "#{} couldn't read it after {elapsed}: {}",
                    turn.id,
                    debug_log::described(error)
                ),
            ),
        }
        match &outcome {
            Err(PreviewError::TooManyRequests { .. }) => {
                self.queue.slow_down(&turn.link);
            }
            Ok(_) => self.queue.site_worked(&turn.link),
            Err(_) => {}
        }
        // Fold into an active Queue item before locking Pending state so lock ordering stays acyclic.
        if let Ok(fetched) = &outcome {
            let mut combined_mirrors = fetched.mirrors.clone();
            crate::mirrors::merge_mirrors(&mut combined_mirrors, &discovered_mirrors);
            if let Ok(Some(folded)) = self
                .queue
                .fold_mirror_for_video(&fetched.video, &combined_mirrors)
            {
                let removed_folded = {
                    let mut state = lock(&self.state);
                    state.reading.remove(&turn.id);
                    if let Some(index) = state.entries.iter().position(|entry| entry.id == turn.id)
                    {
                        state.entries.remove(index);
                        let _ = self.store.delete(turn.id);
                        true
                    } else {
                        false
                    }
                };
                if removed_folded {
                    self.notify();
                    if turn.origin != LinkOrigin::Copied {
                        self.listener.mirror_folded(&folded);
                    }
                }
                return;
            }
        }
        let settings = self.settings.get();
        let mut announce = None;
        let mut announce_to_pick = None;
        let mut folded_notice: Option<crate::mirrors::FoldedMirror> = None;
        let mut preview_urls_to_cache: Vec<String> = Vec::new();
        {
            let mut state = lock(&self.state);
            state.reading.remove(&turn.id);
            if let (Some(site), Some(pause)) = (
                sites::paced_site(&turn.link),
                settings.downloads.pause_for(&turn.link),
            ) {
                state
                    .paced_until
                    .insert(site, Instant::now() + pause.random());
            }
            // Removed while it was read.
            if turn.cancel.is_cancelled() {
                debug_log::write(
                    Area::Pending,
                    format_args!("#{} removed while it was read", turn.id),
                );
                return;
            }
            let Some(index) = state.entries.iter().position(|entry| entry.id == turn.id) else {
                return;
            };
            if creator.is_some() {
                state.entries[index].creator = creator;
            }
            if !discovered_mirrors.is_empty() {
                crate::mirrors::merge_mirrors(
                    &mut state.entries[index].mirrors,
                    &discovered_mirrors,
                );
            }
            let entry_batch_id = state.entries[index].batch_id;
            let entry_link = state.entries[index].link.clone();
            // Why it leaves (or folds into another Pending entry), when it does.
            let fold_target = match &outcome {
                Ok(fetched) => {
                    let mut incoming_keys: HashSet<String> =
                        HashSet::from([crate::mirrors::canonical_mirror_url(&fetched.video.url)]);
                    for mirror in state.entries[index]
                        .mirrors
                        .iter()
                        .chain(fetched.mirrors.iter())
                    {
                        let key = crate::mirrors::canonical_mirror_url(&mirror.url);
                        if !key.is_empty() {
                            incoming_keys.insert(key);
                        }
                    }
                    state.entries.iter().position(|other| {
                        other.id != turn.id
                            && other.state != PendingState::NeedsPicking
                            && (other.fetched.as_ref().is_some_and(|known| {
                                same_video(&known.video, &fetched.video)
                                    || crate::mirrors::same_file_identity(
                                        &known.video,
                                        &fetched.video,
                                    )
                            }) || (!other.mirrors.is_empty()
                                && (incoming_keys
                                    .contains(&crate::mirrors::canonical_mirror_url(&other.link))
                                    || other.mirrors.iter().any(|mirror| {
                                        incoming_keys.contains(
                                            &crate::mirrors::canonical_mirror_url(&mirror.url),
                                        )
                                    }))))
                    })
                }
                Err(error)
                    if !matches!(
                        error,
                        PreviewError::Cancelled
                            | PreviewError::TooManyRequests { .. }
                            | PreviewError::Playlist
                            | PreviewError::PasswordNeeded { .. }
                    ) =>
                {
                    entry_batch_id.and_then(|batch| {
                        state.entries.iter().position(|other| {
                            other.id != turn.id
                                && other.batch_id == Some(batch)
                                && other.state != PendingState::NeedsPicking
                                && crate::mirrors::shares_batch_slug(
                                    &entry_link,
                                    None,
                                    &other.link,
                                    other.fetched.as_ref().map(|f| f.video.title.as_str()),
                                )
                        })
                    })
                }
                Err(_) => None,
            };
            if let Some(target_index) = fold_target {
                let incoming_mirrors = state.entries[index].mirrors.clone();
                let incoming_origin = state.entries[index].origin;
                let incoming_user_selected = state.entries[index].user_selected_mirror;
                match outcome {
                    Ok(fetched) => {
                        let target = &mut state.entries[target_index];
                        if let Some(known) = &target.fetched {
                            crate::mirrors::ensure_mirror(
                                &mut target.mirrors,
                                crate::mirrors::mirror_from_video(
                                    &known.video,
                                    crate::mirrors::MirrorStatus::Ready,
                                ),
                            );
                        } else if target.state == PendingState::Failed
                            && let Some(error) = &target.error
                        {
                            let (status, kind) = crate::mirrors::status_from_preview_error(error);
                            crate::mirrors::set_mirror_status(
                                &mut target.mirrors,
                                &target.link,
                                status,
                                Some(kind),
                            );
                        } else {
                            crate::mirrors::ensure_mirror(
                                &mut target.mirrors,
                                crate::mirrors::MirrorEntry {
                                    url: crate::mirrors::sanitize_url_for_storage(&target.link),
                                    host_name: crate::mirrors::display_host_name(
                                        &target.link,
                                        None,
                                    ),
                                    status: crate::mirrors::MirrorStatus::Untried,
                                    kind: crate::mirrors::MirrorKind::Mirror,
                                    error_kind: None,
                                    site: None,
                                    video_id: None,
                                    checksum: None,
                                },
                            );
                        }
                        crate::mirrors::ensure_mirror(
                            &mut target.mirrors,
                            crate::mirrors::mirror_from_video(
                                &fetched.video,
                                crate::mirrors::MirrorStatus::Ready,
                            ),
                        );
                        crate::mirrors::merge_mirrors(&mut target.mirrors, &incoming_mirrors);
                        crate::mirrors::merge_mirrors(&mut target.mirrors, &fetched.mirrors);
                        let is_exact_same = target
                            .fetched
                            .as_ref()
                            .is_some_and(|known| same_video(&known.video, &fetched.video));
                        let promote = (target.state == PendingState::Failed)
                            || (!target.user_selected_mirror
                                && (incoming_user_selected
                                    || target.fetched.as_ref().is_some_and(|known| {
                                        crate::mirrors::host_rank(&fetched.video.url)
                                            < crate::mirrors::host_rank(&known.video.url)
                                    })));
                        let title = if promote {
                            target.link =
                                crate::mirrors::sanitize_url_for_storage(&fetched.video.url);
                            target.state = PendingState::Ready;
                            target.error = None;
                            let title = fetched.video.title.clone();
                            target.fetched = Some(self.with_left_out_ticked(fetched.clone()));
                            target.user_selected_mirror = incoming_user_selected;
                            title
                        } else {
                            target.fetched.as_ref().map_or_else(
                                || fetched.video.title.clone(),
                                |k| k.video.title.clone(),
                            )
                        };
                        let _ = self.store.update(target);
                        if !is_exact_same && incoming_origin != LinkOrigin::Copied {
                            folded_notice = Some(crate::mirrors::FoldedMirror {
                                title,
                                host_name: crate::mirrors::display_host_name(
                                    &fetched.video.url,
                                    Some(&fetched.video.site_name),
                                ),
                                target: crate::mirrors::FoldTarget::Pending,
                                target_id: target.id,
                            });
                        }
                    }
                    Err(error) => {
                        let (status, kind) = crate::mirrors::status_from_preview_error(&error);
                        let target = &mut state.entries[target_index];
                        if let Some(known) = &target.fetched {
                            crate::mirrors::ensure_mirror(
                                &mut target.mirrors,
                                crate::mirrors::mirror_from_video(
                                    &known.video,
                                    crate::mirrors::MirrorStatus::Ready,
                                ),
                            );
                        } else {
                            crate::mirrors::ensure_mirror(
                                &mut target.mirrors,
                                crate::mirrors::MirrorEntry {
                                    url: crate::mirrors::sanitize_url_for_storage(&target.link),
                                    host_name: crate::mirrors::display_host_name(
                                        &target.link,
                                        None,
                                    ),
                                    status: crate::mirrors::MirrorStatus::Untried,
                                    kind: crate::mirrors::MirrorKind::Mirror,
                                    error_kind: None,
                                    site: None,
                                    video_id: None,
                                    checksum: None,
                                },
                            );
                        }
                        crate::mirrors::merge_mirrors(&mut target.mirrors, &incoming_mirrors);
                        crate::mirrors::set_mirror_status(
                            &mut target.mirrors,
                            &entry_link,
                            status,
                            Some(kind),
                        );
                        let _ = self.store.update(target);
                        if target.state == PendingState::Ready
                            && incoming_origin != LinkOrigin::Copied
                            && let Some(known) = &target.fetched
                        {
                            folded_notice = Some(crate::mirrors::FoldedMirror {
                                title: known.video.title.clone(),
                                host_name: crate::mirrors::display_host_name(&entry_link, None),
                                target: crate::mirrors::FoldTarget::Pending,
                                target_id: target.id,
                            });
                        }
                    }
                }
                debug_log::write(
                    Area::Pending,
                    format_args!(
                        "#{} folded into #{} as mirror",
                        turn.id, state.entries[target_index].id
                    ),
                );
                state.entries.remove(index);
                let _ = self.store.delete(turn.id);
                drop(state);
                self.notify();
                if let Some(folded) = folded_notice {
                    self.listener.mirror_folded(&folded);
                }
                return;
            }
            let leaves = match &outcome {
                Ok(fetched) => {
                    if self.leaves_once_read(turn.origin, &outcome, &turn.link) {
                        Some("in Downloads or the history already".to_owned())
                    } else if turn.origin != LinkOrigin::Added
                        && crate::pixiv_tags::is_banned(
                            &fetched.video,
                            &self.settings.get().downloads.pixiv_banned_tags,
                        )
                    {
                        Some("matches a banned Pixiv tag".to_owned())
                    } else {
                        None
                    }
                }
                Err(PreviewError::Playlist) => listing_here_already(
                    &state.entries,
                    turn.id,
                    &turn.link,
                    turn.cookie_source.as_ref(),
                )
                .then(|| "its channel, playlist or account is in Pending already".to_owned()),
                Err(_) => self
                    .leaves_once_read(turn.origin, &outcome, &turn.link)
                    .then(|| "nothing to download".to_owned()),
            };
            if let Some(reason) = leaves {
                debug_log::write(
                    Area::Pending,
                    format_args!("#{} leaves Pending without a word: {reason}", turn.id),
                );
                state.entries.remove(index);
                let _ = self.store.delete(turn.id);
                drop(state);
                self.notify();
                return;
            }
            if let Some(url) = state.entries[index]
                .creator
                .as_ref()
                .and_then(|c| c.cover_url.as_ref())
            {
                preview_urls_to_cache.push(url.clone());
            }
            match outcome {
                Ok(fetched) => {
                    if let Some(url) = &fetched.video.thumbnail_url {
                        preview_urls_to_cache.push(url.clone());
                    }
                    let video = fetched.video.clone();
                    let incoming_batch = state.entries[index].batch_id;
                    let mut absorbed_mirrors: Vec<crate::mirrors::MirrorEntry> = Vec::new();
                    let mut absorbed_ids: Vec<i64> = Vec::new();
                    if let Some(batch) = incoming_batch {
                        for other in &state.entries {
                            if other.id != turn.id
                                && other.batch_id == Some(batch)
                                && other.state == PendingState::Failed
                                && crate::mirrors::shares_batch_slug(
                                    &video.url,
                                    Some(&video.title),
                                    &other.link,
                                    None,
                                )
                            {
                                absorbed_ids.push(other.id);
                                absorbed_mirrors.extend(other.mirrors.iter().cloned());
                                if let Some(error) = &other.error {
                                    let (status, kind) =
                                        crate::mirrors::status_from_preview_error(error);
                                    crate::mirrors::set_mirror_status(
                                        &mut absorbed_mirrors,
                                        &other.link,
                                        status,
                                        Some(kind),
                                    );
                                }
                            }
                        }
                    }
                    if !absorbed_ids.is_empty() {
                        state
                            .entries
                            .retain(|other| !absorbed_ids.contains(&other.id));
                        for absorbed_id in &absorbed_ids {
                            let _ = self.store.delete(*absorbed_id);
                        }
                    }
                    let Some(index) = state.entries.iter().position(|entry| entry.id == turn.id)
                    else {
                        return;
                    };
                    let entry = &mut state.entries[index];
                    if !fetched.mirrors.is_empty() {
                        crate::mirrors::merge_mirrors(&mut entry.mirrors, &fetched.mirrors);
                    }
                    if !absorbed_mirrors.is_empty() {
                        crate::mirrors::ensure_mirror(
                            &mut entry.mirrors,
                            crate::mirrors::mirror_from_video(
                                &video,
                                crate::mirrors::MirrorStatus::Ready,
                            ),
                        );
                        crate::mirrors::merge_mirrors(&mut entry.mirrors, &absorbed_mirrors);
                    } else if !entry.mirrors.is_empty() {
                        crate::mirrors::ensure_mirror(
                            &mut entry.mirrors,
                            crate::mirrors::mirror_from_video(
                                &video,
                                crate::mirrors::MirrorStatus::Ready,
                            ),
                        );
                    }
                    if entry.clear_removed_on_read {
                        let _ = self.store.forget_removed_video(&video);
                        entry.clear_removed_on_read = false;
                    }
                    let removed_before = self
                        .store
                        .is_removed(&entry.link, Some(&video))
                        .unwrap_or(false);
                    entry.state = PendingState::Ready;
                    entry.fetched = Some(self.with_left_out_ticked(fetched));
                    entry.error = None;
                    // The password that opened it goes with it to the queue.
                    entry.password.clone_from(&opened);
                    let starts = !removed_before
                        && match entry.start_when_read {
                            StartWhenRead::Yes => true,
                            StartWhenRead::IfRightAway => self.downloads_right_away(entry, &video),
                            StartWhenRead::No => {
                                turn.origin == LinkOrigin::Copied
                                    && self.downloads_right_away(entry, &video)
                            }
                        };
                    let started = starts && self.start_once_read(entry);
                    entry.start_when_read = StartWhenRead::No;
                    if !started {
                        debug_log::write(
                            Area::Pending,
                            format_args!("#{} ready, waits to be started", turn.id),
                        );
                    }
                    if started {
                        state.entries.remove(index);
                        let _ = self.store.delete(turn.id);
                    } else {
                        let _ = self.store.update(&state.entries[index]);
                    }
                    if turn.origin == LinkOrigin::Copied && !removed_before {
                        announce = Some((video, started));
                    }
                }
                Err(error) => {
                    let entry = &mut state.entries[index];
                    debug_log::write(
                        Area::Pending,
                        format_args!(
                            "#{} {}",
                            turn.id,
                            match error {
                                PreviewError::Cancelled =>
                                    "waits to be read the next time Tsundoku starts",
                                PreviewError::TooManyRequests { .. } =>
                                    "waits to be read again once its site's wait is over",
                                PreviewError::PasswordNeeded { .. } => "waits for a password",
                                PreviewError::Playlist => "waits to be picked from",
                                _ => "stays, saying it couldn't be read",
                            }
                        ),
                    );
                    // Only removing a link cancels its read, so this is the app closing: read it next time. A site
                    // that asked to slow down is read again once its wait ends.
                    if matches!(
                        error,
                        PreviewError::Cancelled | PreviewError::TooManyRequests { .. }
                    ) {
                        entry.state = PendingState::Waiting;
                    } else if matches!(error, PreviewError::PasswordNeeded { .. }) {
                        // It waits for a password; one that didn't open it isn't kept. Started, it still starts once
                        // a password opens it.
                        entry.state = PendingState::NeedsPassword;
                        entry.error = Some(error);
                        entry.password = None;
                    } else if matches!(error, PreviewError::Playlist) {
                        // It waits to be picked from, even if it was started: nothing starts a whole listing.
                        entry.state = PendingState::NeedsPicking;
                        entry.error = None;
                        entry.start_when_read = StartWhenRead::No;
                        if turn.origin == LinkOrigin::Copied {
                            announce_to_pick = Some(entry.link.clone());
                        }
                    } else {
                        if !entry.mirrors.is_empty() {
                            let (status, error_kind) =
                                crate::mirrors::status_from_preview_error(&error);
                            crate::mirrors::set_mirror_status(
                                &mut entry.mirrors,
                                &entry.link,
                                status,
                                Some(error_kind),
                            );
                        }
                        entry.state = PendingState::Failed;
                        entry.error = Some(error);
                        entry.start_when_read = StartWhenRead::No;
                    }
                    let _ = self.store.update(entry);
                }
            }
            let wake_prefetch = settings.adding.prefetch_profiles
                && state
                    .entries
                    .get(index)
                    .is_some_and(|entry| entry.state == PendingState::NeedsPicking)
                && self.queue_prefetch_if_needed(&mut state, turn.id, false, false);
            if wake_prefetch {
                drop(state);
                self.wake.notify_all();
            }
        }
        if let Some(previews) = crate::preview_thumbnails::previews() {
            for url in &preview_urls_to_cache {
                previews.cache_soon(url);
            }
        }
        self.notify();
        if let Some((video, started)) = announce {
            self.listener.copied_link_read(&video, started);
        }
        if let Some(link) = announce_to_pick {
            self.listener
                .copied_link_to_pick(&link, listing_kind_of(&link));
        }
    }

    /// Pre-fetches the initial listing page for one queued `NeedsPicking` profile off-lock, updating `pending_listings`
    /// and leaving manual opening unblocked if it fails.
    fn run_prefetch(&self, turn: &PrefetchTurn) {
        struct FinishPrefetch<'a> {
            links: &'a PendingLinks,
            id: i64,
        }
        impl Drop for FinishPrefetch<'_> {
            fn drop(&mut self) {
                {
                    let mut state = lock(&self.links.state);
                    state.prefetching.remove(&self.id);
                }
                self.links.wake.notify_all();
            }
        }
        let _finish = FinishPrefetch {
            links: self,
            id: turn.id,
        };

        debug_log::write(
            Area::Pending,
            format_args!(
                "#{} {} pre-fetching profile{}",
                turn.id,
                turn.link,
                if turn.force_refresh { " (refresh)" } else { "" }
            ),
        );
        let outcome = self.reader.read_listing(
            &turn.link,
            turn.cookie_source.as_ref(),
            turn.rule_id.as_deref(),
            &turn.cancel,
        );
        match &outcome {
            Err(PreviewError::TooManyRequests { .. }) => {
                self.queue.slow_down(&turn.link);
            }
            Ok(_) => self.queue.site_worked(&turn.link),
            Err(_) => {}
        }
        let settings = self.settings.get();
        let mut preview_thumbnail = None;
        let mut listing_thumbnails: Vec<String> = Vec::new();
        let mut saved_listing = false;
        let mut should_wake = false;
        {
            let mut state = lock(&self.state);
            state.prefetching.remove(&turn.id);
            if let (Some(site), Some(pause)) = (
                sites::paced_site(&turn.link),
                settings.downloads.pause_for(&turn.link),
            ) {
                state
                    .paced_until
                    .insert(site, Instant::now() + pause.random());
            }
            let still_picking = state
                .entries
                .iter()
                .any(|entry| entry.id == turn.id && entry.state == PendingState::NeedsPicking);
            if turn.cancel.is_cancelled() {
                debug_log::write(
                    Area::Pending,
                    format_args!("#{} {} pre-fetch cancelled", turn.id, turn.link),
                );
            } else if still_picking {
                match outcome {
                    Ok(fresh) => {
                        let listing = if turn.force_refresh {
                            match self.listings.load(turn.id).ok().flatten() {
                                Some((existing, _)) => merge_refresh(fresh, existing),
                                None => fresh,
                            }
                        } else {
                            fresh
                        };
                        if let Err(error) =
                            self.listings.save(turn.id, &listing, seconds_since_epoch())
                        {
                            debug_log::write(
                                Area::Pending,
                                format_args!(
                                    "#{} {} couldn't save pre-fetched listing: {error}",
                                    turn.id, turn.link
                                ),
                            );
                            state.prefetch_errors.insert(
                                turn.id,
                                PreviewError::Failed {
                                    detail: error.to_string(),
                                },
                            );
                        } else {
                            saved_listing = true;
                            preview_thumbnail = listing.thumbnail_url;
                            listing_thumbnails = listing
                                .items
                                .iter()
                                .filter_map(|item| item.video.thumbnail_url.clone())
                                .collect();
                            state.prefetch_errors.remove(&turn.id);
                            debug_log::write(
                                Area::Pending,
                                format_args!(
                                    "#{} {} pre-fetched {} items",
                                    turn.id,
                                    turn.link,
                                    listing.items.len()
                                ),
                            );
                        }
                    }
                    Err(PreviewError::TooManyRequests { .. }) => {
                        if !state.prefetch_queue.iter().any(|job| job.id == turn.id) {
                            state.prefetch_queue.push_back(PrefetchJob {
                                id: turn.id,
                                force_refresh: turn.force_refresh,
                                manual: turn.manual,
                            });
                            should_wake = true;
                        }
                    }
                    Err(PreviewError::Cancelled) => {}
                    Err(error) => {
                        debug_log::write(
                            Area::Pending,
                            format_args!(
                                "#{} {} pre-fetch failed: {}",
                                turn.id,
                                turn.link,
                                debug_log::described(&error)
                            ),
                        );
                        state.prefetch_errors.insert(turn.id, error);
                    }
                }
            }
        }
        if let Some(previews) = crate::preview_thumbnails::previews() {
            if let Some(url) = preview_thumbnail {
                previews.cache_soon(&url);
            }
            if saved_listing {
                if !listing_thumbnails.is_empty() {
                    previews.cache_listing_soon(turn.id, &listing_thumbnails);
                } else {
                    previews.cancel_listing(turn.id);
                }
                if turn.force_refresh {
                    previews.prune_soon();
                }
            }
        }
        if should_wake {
            self.wake.notify_all();
        }
        self.notify();
    }

    /// Runs background Load More / Load New / Load All for one `NeedsPicking` Pending profile off-lock, persisting
    /// every batch to `pending_listings`, queueing low-priority thumbnails, and streaming live events.
    fn run_load_more(&self, turn: &LoadMoreTurn) {
        struct FinishLoadMore<'a> {
            links: &'a PendingLinks,
            id: i64,
            finished_sent: bool,
        }
        impl Drop for FinishLoadMore<'_> {
            fn drop(&mut self) {
                {
                    let mut state = lock(&self.links.state);
                    state.loading_more.remove(&self.id);
                }
                self.links.wake.notify_all();
                if !self.finished_sent {
                    let item_count = self.links.listing_item_count(self.id);
                    self.links
                        .listener
                        .load_more_event(&PendingLoadMoreEvent::Finished {
                            id: self.id,
                            error: None,
                            item_count,
                        });
                    self.links.notify();
                }
            }
        }
        let mut finish = FinishLoadMore {
            links: self,
            id: turn.id,
            finished_sent: false,
        };

        let shown_site = listing::shown_site(&turn.more.link);
        debug_log::write(
            Area::Pending,
            format_args!("#{} {} loading more ({:?})", turn.id, turn.link, turn.read),
        );
        let outcome = self.reader.read_more(
            &turn.more,
            turn.read,
            turn.rule_id.as_deref(),
            &turn.cancel,
            &mut |mut batch| {
                let still_picking = {
                    let state = lock(&self.state);
                    !turn.cancel.is_cancelled()
                        && state.entries.iter().any(|entry| {
                            entry.id == turn.id && entry.state == PendingState::NeedsPicking
                        })
                };
                if !still_picking {
                    return Err(PreviewError::Cancelled);
                }
                listing::mark_items(
                    &mut batch.items,
                    |site, id| self.history.last_download(site, id),
                    |site, id| self.queue.contains(site, id),
                )
                .map_err(|error| PreviewError::Failed {
                    detail: error.to_string(),
                })?;
                let more_to_come = batch.more.is_some();
                let new_count = batch
                    .items
                    .iter()
                    .filter(|item| item.last_download.is_none() && !item.in_queue)
                    .count();
                let _ = self
                    .listings
                    .add_batch(turn.id, &batch, seconds_since_epoch());
                let thumb_urls: Vec<String> = batch
                    .items
                    .iter()
                    .filter_map(|item| item.video.thumbnail_url.clone())
                    .collect();
                if !thumb_urls.is_empty()
                    && let Some(previews) = crate::preview_thumbnails::previews()
                {
                    previews.append_listing_soon(turn.id, &thumb_urls);
                }
                self.notify();
                self.listener.load_more_event(&PendingLoadMoreEvent::Items {
                    id: turn.id,
                    batch: Box::new(batch),
                });
                match self.queue.site_wait(&turn.more.link) {
                    Some(_) if more_to_come => Err(PreviewError::too_many_requests(String::new())),
                    _ => Ok(u32::try_from(new_count).unwrap_or(u32::MAX)),
                }
            },
            &|until| {
                {
                    let mut state = lock(&self.state);
                    if let Some(active) = state.loading_more.get_mut(&turn.id) {
                        match until {
                            Some(ts) => {
                                active.pause_site = Some(shown_site.clone());
                                active.pause_until = Some(ts);
                            }
                            None => {
                                active.pause_site = None;
                                active.pause_until = None;
                            }
                        }
                    }
                }
                let event = match until {
                    Some(ts) => PendingLoadMoreEvent::Paused {
                        id: turn.id,
                        site: shown_site.clone(),
                        until: ts,
                    },
                    None => PendingLoadMoreEvent::Resumed { id: turn.id },
                };
                self.listener.load_more_event(&event);
            },
            &|progress| {
                {
                    let mut state = lock(&self.state);
                    if let Some(active) = state.loading_more.get_mut(&turn.id) {
                        active.progress = Some(progress.clone());
                    }
                }
                self.listener
                    .load_more_event(&PendingLoadMoreEvent::Progress {
                        id: turn.id,
                        progress,
                    });
            },
        );
        let final_error = match outcome {
            Ok(()) => {
                self.queue.site_worked(&turn.more.link);
                None
            }
            Err(PreviewError::Cancelled) => None,
            Err(PreviewError::TooManyRequests { detail, .. }) => {
                let wait = self
                    .queue
                    .site_wait(&turn.more.link)
                    .or_else(|| self.queue.slow_down(&turn.more.link));
                Some(PreviewError::TooManyRequests {
                    detail,
                    site: wait.as_ref().map(|wait| wait.site.clone()),
                    until: wait.map(|wait| wait.until),
                })
            }
            Err(error) => Some(error),
        };
        let settings = self.settings.get();
        {
            let mut state = lock(&self.state);
            state.loading_more.remove(&turn.id);
            if let (Some(site), Some(pause)) = (
                sites::paced_site(&turn.more.link),
                settings.downloads.pause_for(&turn.more.link),
            ) {
                state
                    .paced_until
                    .insert(site, Instant::now() + pause.random());
            }
            let still_picking = state
                .entries
                .iter()
                .any(|entry| entry.id == turn.id && entry.state == PendingState::NeedsPicking);
            if turn.cancel.is_cancelled() || !still_picking {
                state.load_more_errors.remove(&turn.id);
            } else if let Some(error) = &final_error {
                state.load_more_errors.insert(turn.id, error.clone());
            } else {
                state.load_more_errors.remove(&turn.id);
            }
        }
        finish.finished_sent = true;
        let item_count = self.listing_item_count(turn.id);
        let emitted_error = if turn.cancel.is_cancelled() {
            None
        } else {
            final_error
        };
        self.listener
            .load_more_event(&PendingLoadMoreEvent::Finished {
                id: turn.id,
                error: emitted_error,
                item_count,
            });
        self.wake.notify_all();
        self.notify();
    }

    /// Whether the queue or the history has the video (or one of its mirrors) already.
    fn has_video(&self, video: &VideoInfo) -> bool {
        self.queue.contains_video_or_mirror(video, &[])
            || self
                .history
                .last_download_for_video(video, &[])
                .ok()
                .flatten()
                .is_some()
    }

    /// Adds a link started before it was read, or that downloads right away, to the queue, unless the history has it:
    /// then it stays, marked, for the user to decide. A video starts with the preset a rule picks, else the one picked
    /// when it was started, else the default one. Whether it went to the queue.
    fn start_once_read(&self, entry: &mut Entry) -> bool {
        entry.start_when_read = StartWhenRead::No;
        let Some(fetched) = &entry.fetched else {
            return false;
        };
        let downloaded_before = self
            .history
            .last_download_for_video(&fetched.video, &entry.mirrors)
            .ok()
            .flatten()
            .is_some();
        if downloaded_before {
            debug_log::write(
                Area::Pending,
                format_args!(
                    "#{} {} doesn't start by itself: downloaded before",
                    entry.id, entry.link
                ),
            );
            return false;
        }
        if fetched.video.post.is_none()
            && fetched.video.files.is_none()
            && entry.direct.is_none()
            && self
                .start_preset(
                    &fetched.video,
                    None,
                    entry.rule_id.as_deref(),
                    entry.preset_id.as_deref(),
                )
                .is_some_and(|preset| preset.is_ask())
        {
            debug_log::write(
                Area::Pending,
                format_args!(
                    "#{} {} waits in Pending for quality selection",
                    entry.id, entry.link
                ),
            );
            return false;
        }
        self.enqueue(entry, None, entry.preset_id.as_deref(), Vec::new())
            .is_ok()
    }

    #[allow(clippy::too_many_arguments)]
    fn present(
        &self,
        entry: Entry,
        saved_listing: Option<PendingListingSummary>,
        prefetch_state: Option<PrefetchState>,
        prefetch_error: Option<PreviewError>,
        load_more_state: Option<LoadMoreState>,
        load_more_error: Option<PreviewError>,
        last_download: Option<crate::history::PastDownload>,
        in_queue: bool,
        removed_before: bool,
        download_right_away: bool,
    ) -> PendingLink {
        let hold = (entry.state == PendingState::Waiting
            || prefetch_state == Some(PrefetchState::Queued)
            || load_more_state == Some(LoadMoreState::Queued))
        .then(|| self.queue.site_wait(&entry.link))
        .flatten();
        let custom_name = entry.custom_name;
        let mirrors = entry.mirrors;
        let preview = entry.fetched.map(|mut fetched| {
            if let Some(custom) = &custom_name {
                fetched.video.title = custom.clone();
            }
            VideoPreview {
                last_download,
                in_queue,
                missing_js_runtime: fetched.missing_js_runtime,
                video: fetched.video,
                mirrors: mirrors.clone(),
            }
        });
        let listing = (entry.state == PendingState::NeedsPicking)
            .then(|| listing_kind_of(&entry.link))
            .flatten();
        let creator_picture = entry.creator.as_ref().and_then(|creator| {
            crate::creator_pictures::pictures()?.file_of(&creator.site, &creator.id)
        });
        let cookie_source = entry.cookie_source;
        let start_when_read = match entry.start_when_read {
            StartWhenRead::No => false,
            StartWhenRead::Yes => true,
            StartWhenRead::IfRightAway => download_right_away,
        };
        PendingLink {
            id: entry.id,
            link: entry.link,
            state: entry.state,
            preview,
            error: entry.error,
            preset_id: entry.preset_id,
            folder: entry.folder,
            rule_id: entry.rule_id,
            start_when_read,
            added_at: entry.added_at,
            caught: entry.origin == LinkOrigin::Copied,
            from_file: entry.origin == LinkOrigin::File,
            from_page: entry.origin == LinkOrigin::Page,
            hold,
            listing,
            creator: entry.creator,
            creator_picture,
            saved_listing,
            custom_name,
            prefetch_state,
            prefetch_error,
            load_more_state,
            load_more_error,
            package_id: entry.package_id,
            cookie_source,
            removed_before,
            mirrors,
            followed_link: entry.direct.and_then(|direct| direct.followed_link),
        }
    }

    /// Whether the link's site waits after answering "too many requests", or is Pixiv while a warning from it stops
    /// Tsundoku's requests (`pixiv_warning`).
    fn site_waits(&self, link: &str) -> bool {
        self.queue.site_wait(link).is_some() || crate::pixiv_warning::holds(link)
    }

    /// Tells the listener the links changed: at once when the last notice went out a while ago (`change_gap`), else
    /// once that's up, with the list as it is then (`change_notices::send_due`).
    fn notify(&self) {
        // A link gone may have been the last to refer to its creator's picture.
        if let Some(pictures) = crate::creator_pictures::pictures() {
            pictures.prune_soon();
        }
        if let Some(previews) = crate::preview_thumbnails::previews() {
            previews.prune_soon();
        }
        let count = lock(&self.state).entries.len();
        if self.notices.send_now(change_gap(count)) {
            self.send_changes();
        }
    }

    fn send_changes(&self) {
        let links = self.list();
        self.listener.changed(&links);
    }

    /// Whether a link leaves once read, without a word: the rule for each origin, in one place. A link added by hand
    /// always stays, to say what it is or why it couldn't be read. A copied link leaves when there's nothing to
    /// download (`nothing_to_download`) or the queue or the history has its video, since nobody picked it. A link from
    /// a file, or one a page sent, leaves when there's nothing to download, and otherwise stays as one added by hand
    /// does: marked when it was downloaded before. (A second link to a video already here leaves whatever its origin,
    /// and so does a second link to a channel, playlist or account here already: `listing_here_already`.)
    fn leaves_once_read(
        &self,
        origin: LinkOrigin,
        outcome: &Result<Fetched, PreviewError>,
        link: &str,
    ) -> bool {
        match (origin, outcome) {
            (LinkOrigin::Added, _) => false,
            (LinkOrigin::Copied | LinkOrigin::File | LinkOrigin::Page, Err(error)) => {
                nothing_to_download(error, link)
            }
            (LinkOrigin::Copied, Ok(fetched)) => self.has_video(&fetched.video),
            (LinkOrigin::File | LinkOrigin::Page, Ok(_)) => false,
        }
    }
}

/// Schedules waiting links, background Load More jobs, and background profile pre-fetches across distinct idle sites.
fn read_links(links: &Weak<PendingLinks>) {
    while let Some(links) = links.upgrade() {
        let (turns, prefetches, load_mores) = links.next_batch_to_read();
        if turns.is_empty() && prefetches.is_empty() && load_mores.is_empty() {
            links.wait_for_work();
            continue;
        }
        for turn in load_mores {
            let worker = Arc::downgrade(&links);
            thread::spawn(move || {
                if let Some(links) = worker.upgrade() {
                    links.run_load_more(&turn);
                }
            });
        }
        for turn in turns {
            let worker = Arc::downgrade(&links);
            thread::spawn(move || {
                if let Some(links) = worker.upgrade() {
                    links.read(&turn);
                }
            });
        }
        for turn in prefetches {
            let worker = Arc::downgrade(&links);
            thread::spawn(move || {
                if let Some(links) = worker.upgrade() {
                    links.run_prefetch(&turn);
                }
            });
        }
    }
}

/// Whether Start All takes a link: not one that couldn't be read, needs a password or picking, is in the queue, was
/// downloaded before or starts once read already, nor a copied link still being checked. The Pending view's own Start
/// All matches it.
pub fn starts_with_all(link: &PendingLink) -> bool {
    let checking = (link.caught || link.from_file || link.from_page)
        && matches!(link.state, PendingState::Waiting | PendingState::Reading);
    !matches!(
        link.state,
        PendingState::Failed | PendingState::NeedsPassword | PendingState::NeedsPicking
    ) && !link.removed_before
        && !checking
        && !link.start_when_read
        && link
            .preview
            .as_ref()
            .is_none_or(|preview| !preview.in_queue && preview.last_download.is_none())
}

/// A link's turn to be read.
struct Turn {
    id: i64,
    link: String,
    origin: LinkOrigin,
    /// The password to read it with first: the one typed on its row, else the history's for the link.
    password: Option<Password>,
    /// `password` was typed on its row, so it's wrong if the link still needs one, and no other is tried.
    typed: bool,
    cookie_source: Option<CookieSource>,
    rule_id: Option<String>,
    cancel: CancelToken,
}

/// Whether a copied link's error means there's nothing there to download, rather than something to fix such as
/// signing in: then it leaves without a word. A channel, playlist or account (`Playlist`) has plenty, and needs
/// picking; a page of several items that can't be listed (`NotListable`) has nothing Tsundoku can offer.
fn nothing_to_download(error: &PreviewError, link: &str) -> bool {
    match error {
        PreviewError::InvalidLink
        | PreviewError::UnsupportedSite
        // A short link to such a site, as the site's own link would be.
        | PreviewError::ShortLinkToUnsupportedSite { .. }
        | PreviewError::NoVideo { .. }
        | PreviewError::NotListable { .. } => true,
        // Without gallery-dl, a page with no video may be images; on a site that isn't about images, it's more
        // likely just a page.
        PreviewError::ImagesNotSetUp => !sites::prefers_images(link),
        _ => false,
    }
}

/// Canonical concurrency bucket for `link` (`sites::site_of`'s key, or empty string if hostless).
fn site_key(link: &str) -> String {
    sites::site_of(link)
        .map(|site| site.key)
        .unwrap_or_default()
}

struct PrefetchTurn {
    id: i64,
    link: String,
    cookie_source: Option<CookieSource>,
    rule_id: Option<String>,
    force_refresh: bool,
    manual: bool,
    cancel: CancelToken,
}

struct LoadMoreTurn {
    id: i64,
    link: String,
    more: crate::listing::ListingMore,
    read: crate::listing::MoreRead,
    rule_id: Option<String>,
    cancel: CancelToken,
}

/// Sites currently occupied by a link read, a profile pre-fetch, or a background Load More job.
fn busy_sites_set(state: &Contents) -> HashSet<&str> {
    state
        .reading
        .values()
        .chain(state.prefetching.values())
        .map(|active| active.site.as_str())
        .chain(
            state
                .loading_more
                .values()
                .map(|active| active.site.as_str()),
        )
        .collect()
}

fn has_ready_load_more(state: &Contents, now: Instant, site_waits: impl Fn(&str) -> bool) -> bool {
    let busy_sites = busy_sites_set(state);
    state.load_more_queue.iter().any(|job| {
        state
            .entries
            .iter()
            .find(|entry| entry.id == job.id && entry.state == PendingState::NeedsPicking)
            .is_some_and(|entry| {
                !busy_sites.contains(site_key(&entry.link).as_str())
                    && paced_site_ready(state, &entry.link, now)
                    && !site_waits(&entry.link)
            })
    })
}

fn next_load_more(
    state: &mut Contents,
    now: Instant,
    site_waits: impl Fn(&str) -> bool,
) -> Option<LoadMoreTurn> {
    state.load_more_queue.retain(|job| {
        state
            .entries
            .iter()
            .any(|entry| entry.id == job.id && entry.state == PendingState::NeedsPicking)
    });
    let busy_sites = busy_sites_set(state);
    let position = state.load_more_queue.iter().position(|job| {
        state
            .entries
            .iter()
            .find(|entry| entry.id == job.id)
            .is_some_and(|entry| {
                !busy_sites.contains(site_key(&entry.link).as_str())
                    && paced_site_ready(state, &entry.link, now)
                    && !site_waits(&entry.link)
            })
    })?;
    let job = state.load_more_queue.remove(position)?;
    let entry = state.entries.iter().find(|entry| entry.id == job.id)?;
    let link = entry.link.clone();
    let rule_id = entry.rule_id.clone();
    let cancel = CancelToken::new();
    let site = site_key(&link);
    state.loading_more.insert(
        job.id,
        ActiveLoadMore {
            site,
            read: job.read,
            cancel: cancel.clone(),
            progress: None,
            pause_site: None,
            pause_until: None,
        },
    );
    Some(LoadMoreTurn {
        id: job.id,
        link,
        more: job.more,
        read: job.read,
        rule_id,
        cancel,
    })
}

fn paced_site_ready(state: &Contents, link: &str, now: Instant) -> bool {
    sites::paced_site(link)
        .and_then(|site| state.paced_until.get(&site))
        .is_none_or(|until| *until <= now)
}

/// Where the next link to read is: one the person just typed a password for, else the oldest waiting one, leaving
/// sites already reading or pre-fetching, paced sites while their pause runs, and sites that asked to slow down (`site_waits`).
fn readable(state: &Contents, now: Instant, site_waits: impl Fn(&str) -> bool) -> Option<usize> {
    let busy_sites = busy_sites_set(state);
    let ready = |entry: &Entry| {
        entry.state == PendingState::Waiting
            && !busy_sites.contains(site_key(&entry.link).as_str())
            && paced_site_ready(state, &entry.link, now)
            && !site_waits(&entry.link)
    };
    state
        .entries
        .iter()
        .position(|entry| ready(entry) && entry.password.is_some())
        .or_else(|| state.entries.iter().position(ready))
}

fn has_ready_prefetch(
    state: &Contents,
    now: Instant,
    downloads_paused: bool,
    site_waits: impl Fn(&str) -> bool,
) -> bool {
    let busy_sites = busy_sites_set(state);
    state.prefetch_queue.iter().any(|job| {
        (job.manual || !downloads_paused)
            && state
                .entries
                .iter()
                .find(|entry| entry.id == job.id && entry.state == PendingState::NeedsPicking)
                .is_some_and(|entry| {
                    !busy_sites.contains(site_key(&entry.link).as_str())
                        && paced_site_ready(state, &entry.link, now)
                        && !site_waits(&entry.link)
                })
    })
}

fn next_prefetch(
    state: &mut Contents,
    now: Instant,
    downloads_paused: bool,
    site_waits: impl Fn(&str) -> bool,
) -> Option<PrefetchTurn> {
    // Discard stale jobs whose entries were removed or left NeedsPicking first.
    state.prefetch_queue.retain(|job| {
        state
            .entries
            .iter()
            .any(|entry| entry.id == job.id && entry.state == PendingState::NeedsPicking)
    });
    let busy_sites = busy_sites_set(state);
    let position = state.prefetch_queue.iter().position(|job| {
        (job.manual || !downloads_paused)
            && state
                .entries
                .iter()
                .find(|entry| entry.id == job.id)
                .is_some_and(|entry| {
                    !busy_sites.contains(site_key(&entry.link).as_str())
                        && paced_site_ready(state, &entry.link, now)
                        && !site_waits(&entry.link)
                })
    })?;
    let job = state.prefetch_queue.remove(position)?;
    let entry = state.entries.iter().find(|entry| entry.id == job.id)?;
    let link = entry.link.clone();
    let cookie_source = entry.cookie_source.clone();
    let rule_id = entry.rule_id.clone();
    let cancel = CancelToken::new();
    let site = site_key(&link);
    state.prefetching.insert(
        job.id,
        ActiveRead {
            site,
            cancel: cancel.clone(),
        },
    );
    Some(PrefetchTurn {
        id: job.id,
        link,
        cookie_source,
        rule_id,
        force_refresh: job.force_refresh,
        manual: job.manual,
        cancel,
    })
}

/// What a link's address says it lists: a channel, a playlist or an account.
fn listing_kind_of(link: &str) -> Option<ListingKind> {
    listing::listing_link(link).map(|listing| listing.kind)
}

/// Whether another link here needs picking from the same channel, playlist or account as `link`, told by the page
/// their addresses list (`youtube.com/@name` and `youtube.com/@name/shorts` both list its Videos tab).
fn listing_here_already(
    entries: &[Entry],
    id: i64,
    link: &str,
    cookie_source: Option<&CookieSource>,
) -> bool {
    let Some(page) = listing::listing_link(link).map(|listing| listing.link) else {
        return false;
    };
    entries.iter().any(|other| {
        other.id != id
            && other.state == PendingState::NeedsPicking
            && other.cookie_source.as_ref() == cookie_source
            && listing::listing_link(&other.link).is_some_and(|listing| listing.link == page)
    })
}

/// Whether a link, not one a browser started already, leads to a known window site's file.
fn leads_to(entry: &Entry, file: &(Host, String)) -> bool {
    entry.direct.is_none() && windowed::file_of(&entry.link).as_ref() == Some(file)
}

/// What was picked for a link, for the browser's download of its file.
fn picked_for(entry: Option<&Entry>) -> QueueAddOptions {
    entry.map_or_else(QueueAddOptions::default, |entry| QueueAddOptions {
        folder: entry.folder.clone(),
        rule_id: entry.rule_id.clone(),
        custom_name: entry.custom_name.clone(),
        package_id: entry.package_id,
        mirrors: entry.mirrors.clone(),
        ..QueueAddOptions::default()
    })
}

fn same_video(first: &VideoInfo, second: &VideoInfo) -> bool {
    first.site == second.site && first.video_id == second.video_id
}

fn normalize_id(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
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

#[cfg(test)]
mod tests;
