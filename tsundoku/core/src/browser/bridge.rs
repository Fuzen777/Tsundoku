//! The app's end of the hand-over: each helper's connection (the pipe), speaking the extension's messages, which the
//! helper passes on unchanged.
//!
//! - `helper` (the helper's own first word): which browser started it.
//! - `hello`: the extension's version, the browser's, its enabled state. Answered with the app's version, the
//!   extension it ships, and whether Take mode is enabled (`take`).
//! - `offer`: a download the browser has. Noted in Seen, probed (`look::probe`), and answered with `take`, `match`,
//!   `reason`, `status`, `ms`. In Take mode, a matching live `Response` is held briefly until `decision`.
//! - `decision`: how long the answer took, whether the browser's copy was cancelled (Take) or finished first (Adopt).
//! - `browserFinished`, and `event`s: a download the browser finished (adopted in Take mode unless excluded) or stopped,
//!   or a form it never offered.
//! - `getCookies` / `eraseDownload` / `config`: app-to-extension messages over active connections.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use reqwest::Url;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

use super::frames::{read_frame, write_frame};
use super::look::{self, LeftReason, LookAnswer, ProbeBody, reason_in_words};
use super::offer::{BrowserImageBatch, BrowserStream, MAX_SEND_IMAGES, Offer, OfferVia, host_of};
use super::picked_folder;
use super::registration::HelperRegistration;
use super::seen::{BrowserOutcome, SEEN_KEPT, SeenDownload, SeenList, SeenRuleContext};
use crate::app_info::compare_versions;
use crate::atomic_file::write_atomically;
use crate::browsers::ExtensionsPage;
use crate::debug_log::{self, Area};
use crate::downloads::{AdoptedDirect, BrowserCookies, TakenDirect};
use crate::extension_sign_ins::{self, ExtensionSignIns};
use crate::history::PastDownload;
use crate::hosts::page_names::{self, NamedFile};
use crate::page_files::{MOST_ITEMS, SentPage};
use crate::pending::files::MAX_FILE_BYTES;
use crate::rules::{TakeBrowserAction, TakeBrowserRule};
use crate::settings::{Accent, AppearanceSettings, CookiesBrowser, DEFAULT_CUSTOM_ACCENT, Theme};
use crate::site_accounts::SiteCookie;
use crate::site_limits::now_ms;
use crate::toast_stack::{NotificationKind, NotificationTarget, NotificationTone};

fn default_extension_toast_target() -> NotificationTarget {
    NotificationTarget::Pending
}

/// Confirmation toast forwarded from the browser extension into Tsundoku's unified stacking overlay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionToast {
    pub tone: NotificationTone,
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default = "default_extension_toast_target")]
    pub target: NotificationTarget,
    #[serde(default)]
    pub kind: Option<NotificationKind>,
}

/// The concrete light/dark look Tsundoku is currently rendering (even when `Theme::Auto` is active).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResolvedTheme {
    Light,
    Dark,
}

/// Theme and accent settings shared with the browser extension so its popup, options, and in-page toasts stay
/// matched with Tsundoku (`AppearanceSettings` subset).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionAppearance {
    pub theme: Theme,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_theme: Option<ResolvedTheme>,
    pub accent: Accent,
    pub custom_accent: String,
}

impl ExtensionAppearance {
    /// Builds an extension appearance payload, resolving `Theme::Auto` with `system_theme` when known.
    pub fn from_settings(
        settings: &AppearanceSettings,
        system_theme: Option<ResolvedTheme>,
    ) -> Self {
        let checked = settings.clone().checked();
        let resolved_theme = match checked.theme {
            Theme::Light => Some(ResolvedTheme::Light),
            Theme::Dark => Some(ResolvedTheme::Dark),
            Theme::Auto => system_theme,
        };
        Self {
            theme: checked.theme,
            resolved_theme,
            accent: checked.accent,
            custom_accent: checked.custom_accent,
        }
    }
}

impl Default for ExtensionAppearance {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            resolved_theme: None,
            accent: Accent::Indigo,
            custom_accent: DEFAULT_CUSTOM_ACCENT.to_owned(),
        }
    }
}

impl From<&AppearanceSettings> for ExtensionAppearance {
    fn from(settings: &AppearanceSettings) -> Self {
        Self::from_settings(settings, None)
    }
}

/// The file in the extension's folder that keeps the last browser connected.
const LAST_CONNECTION_FILE: &str = "last-connection.json";

/// What `LAST_CONNECTION_FILE` holds: each browser's last connection, or an older version's one for all.
#[derive(Deserialize)]
#[serde(untagged)]
enum KeptConnections {
    Each(Vec<BrowserConnection>),
    One(BrowserConnection),
}
/// The most file pages read from one message: as many as anyone has open at once.
const MOST_FILE_PAGES: usize = 200;
/// The reason Firefox gives a download the person cancelled.
const CANCELLED_BY_USER: &str = "USER_CANCELED";
/// How long an un-decided `PendingTake` keeps its live HTTP `Response` before dropping it.
const PENDING_TAKE_TIMEOUT: Duration = Duration::from_secs(15);
/// How long `cookies_for` waits for the extension to answer `getCookies`.
const COOKIES_WAIT: Duration = Duration::from_secs(5);
/// How long an adopted browser `.torrent` file waits on disk before moving to the Windows Recycle Bin, so a racing
/// browser `"Open with Tsundoku"` launch does not hit a missing-file error.
pub const ADOPTED_TORRENT_CLEANUP_DELAY: Duration = Duration::from_secs(2);
/// Trailing debounce interval coalescing bursts of desktop list changes into a single `urlStatusesChanged` push.
const URL_STATUS_DEBOUNCE: Duration = Duration::from_millis(250);

/// A browser that connected through the helper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BrowserConnection {
    /// The browser's program, as "Zen", when the helper could tell.
    pub browser: Option<String>,
    /// What the browser tells extensions it is, as "Firefox 161.0.1".
    pub engine: Option<String>,
    /// The extension's version.
    pub extension: Option<String>,
    /// Whether the extension is paused in this browser ("off") or active ("on" / "look").
    pub mode: Option<String>,
    /// What opens the browser: its program, or a packaged one's app (`system::opener_of`).
    #[serde(default)]
    pub opener: Option<String>,
    /// When it said hello, in milliseconds since 1970.
    #[ts(type = "number")]
    pub at: i64,
}

/// A browser the extension has connected from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownBrowser {
    /// Its last connection.
    pub last: BrowserConnection,
    /// Whether it's connected now.
    pub connected: bool,
}

/// A browser on this PC, for its row in Settings → Browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BrowserRow {
    /// `None` for one that connected but Tsundoku doesn't know.
    pub browser: Option<CookiesBrowser>,
    /// Its name, as "Dia".
    pub name: String,
    /// Whether it's Chromium-based, which loads the extension as a folder.
    pub chromium: bool,
    /// Where the extension is installed in it.
    pub extensions_page: ExtensionsPage,
    /// Its last connection, or `None` before the extension is in it.
    pub last: Option<BrowserConnection>,
    /// Whether it's connected now.
    pub connected: bool,
    /// Its extension is older than the one this app ships, and has to be installed again. A Chromium-based browser
    /// loads the new one by itself.
    pub outdated: bool,
}

/// The rows of the browsers `used` on this PC, in their order, then of any other that connected (`known`).
pub fn browser_rows(
    used: &[CookiesBrowser],
    known: Vec<KnownBrowser>,
    shipped: &str,
) -> Vec<BrowserRow> {
    let mut known: Vec<(Option<CookiesBrowser>, KnownBrowser)> = known
        .into_iter()
        .map(|known| {
            let name = known.last.browser.as_deref();
            (name.and_then(crate::browsers::browser_named), known)
        })
        .collect();
    let mut rows: Vec<BrowserRow> = used
        .iter()
        .map(|browser| {
            let known = known
                .iter()
                .position(|(named, _)| *named == Some(*browser))
                .map(|at| known.remove(at).1);
            browser_row(Some(*browser), known, shipped)
        })
        .collect();
    rows.extend(
        known
            .into_iter()
            .map(|(browser, known)| browser_row(browser, Some(known), shipped)),
    );
    rows
}

fn browser_row(
    browser: Option<CookiesBrowser>,
    known: Option<KnownBrowser>,
    shipped: &str,
) -> BrowserRow {
    let connected = known.as_ref().is_some_and(|known| known.connected);
    let last = known.map(|known| known.last);
    let chromium = browser.map_or_else(
        || {
            last.as_ref()
                .and_then(|last| last.engine.as_deref())
                .is_some_and(|engine| engine.starts_with("Chromium"))
        },
        CookiesBrowser::is_chromium_family,
    );
    let outdated = !chromium
        && last
            .as_ref()
            .and_then(|last| last.extension.as_deref())
            .is_some_and(|installed| {
                compare_versions(installed, shipped) == std::cmp::Ordering::Less
            });
    BrowserRow {
        browser,
        name: browser
            .map(|browser| browser.display_name().to_owned())
            .or_else(|| last.as_ref()?.browser.clone())
            .unwrap_or_default(),
        chromium,
        extensions_page: crate::browsers::extensions_page(browser.unwrap_or(if chromium {
            CookiesBrowser::Chromium
        } else {
            CookiesBrowser::Firefox
        })),
        last,
        connected,
        outdated,
    }
}

/// Where the hand-over stands, for Settings → Browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BrowserStatus {
    /// Whether the browser can start this copy as its helper.
    pub helper: HelperRegistration,
    /// Why the app can't hear the helper, when its pipe couldn't be made.
    pub pipe_error: Option<String>,
    /// What happens to the browser's downloads when no rule decides (Settings → Browser & Capture).
    pub take: TakeBrowserAction,
    /// The browsers on this PC, and any other that connected.
    pub browsers: Vec<BrowserRow>,
    /// The extension this app ships.
    pub extension: ShippedExtension,
}

/// The extension this app ships, packed in the data folder (`extension::write`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ShippedExtension {
    pub version: String,
    /// The packed file's path, for Firefox-based browsers, unless writing it failed.
    pub file: Option<String>,
    /// The folder Chromium-based browsers load, unless writing it failed.
    pub folder: Option<String>,
    /// Why writing one of them failed.
    pub error: Option<String>,
}

/// What sending a link or page from the browser extension resulted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SentLinkOutcome {
    Torrents,
    Pending,
    AlreadyHere,
    Nothing,
}

/// What sending a batch of scanned images from the browser extension resulted in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SentImagesOutcome {
    pub added: u32,
    pub already_here: u32,
    pub package_id: Option<i64>,
}

/// Whether a live item shown in the extension popup's Downloads tab is a queue download or a torrent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExtensionDownloadKind {
    Download,
    Torrent,
}

/// Normalized state shown in the extension popup's Downloads tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExtensionDownloadState {
    Downloading,
    Waiting,
    Paused,
    Seeding,
    Finished,
    Failed,
}

/// Lightweight summary row sent to the browser extension popup's Downloads tab.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionDownloadItem {
    pub id: i64,
    pub kind: ExtensionDownloadKind,
    pub title: String,
    pub site: String,
    pub state: ExtensionDownloadState,
    pub percent: Option<f64>,
    pub downloaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub speed: Option<u64>,
    pub error: Option<String>,
    pub added_at: i64,
    pub can_show_in_folder: bool,
}

/// Snapshot of active and recent Tsundoku downloads and torrents for the extension popup.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionDownloadsSnapshot {
    pub items: Vec<ExtensionDownloadItem>,
    pub active_count: u32,
    pub paused_everything: bool,
    pub overall_percent: Option<u8>,
    pub has_failed: bool,
}

/// Connected-only aggregate progress pushed to the browser extension's toolbar icon.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionProgressIndicator {
    pub active: bool,
    pub percent: Option<u8>,
    pub failed: bool,
}

/// Quick control action sent from the extension popup's Downloads tab.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionDownloadControl {
    pub action: String,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub id: Option<i64>,
}

/// How often the live Downloads subscriber pump checks for changes while a popup is open.
const SUBSCRIBER_POLL_INTERVAL: Duration = Duration::from_millis(800);

/// What the bridge tells the app's UI.
pub trait BridgeListener: Send + Sync {
    /// A download in Seen changed.
    fn seen(&self, download: &SeenDownload);
    /// Seen in the Browser was cleared.
    fn seen_cleared(&self) {}
    /// A browser download matched Downloaded Before and was sent to Pending.
    fn duplicate_caught(&self, _name: &str, _downloaded_at: i64) {}
    /// A browser connected or left, or Take mode changed.
    fn connections_changed(&self);
}

/// How the bridge hands taken or adopted browser downloads and torrents to the core.
pub trait TakeSink: Send + Sync {
    fn take_browser_download(&self, taken: TakenDirect) -> Result<i64, String>;
    fn take_browser_duplicate(
        &self,
        taken: TakenDirect,
        previous: PastDownload,
    ) -> Result<i64, String>;
    fn find_browser_duplicate(&self, offer: &Offer, size: Option<u64>) -> Option<PastDownload>;
    fn adopt_browser_download(&self, adopted: AdoptedDirect) -> Result<bool, String>;
    fn is_valid_torrent(&self, bytes: &[u8]) -> bool;
    fn take_browser_torrent(
        &self,
        name: &str,
        bytes: &[u8],
        source_path: Option<&Path>,
        skip_duplicate: bool,
    ) -> Result<bool, String>;
    fn take_browser_magnet(&self, link: &str, skip_duplicate: bool) -> Result<bool, String>;
    fn take_browser_rule(
        &self,
        offer: &Offer,
        size: Option<u64>,
        is_torrent: bool,
    ) -> Option<TakeBrowserRule>;
    fn take_browser_depends_on_size(&self) -> bool;
    fn take_browser_rule_for_magnet(
        &self,
        link: &str,
        page: Option<&str>,
    ) -> Option<TakeBrowserRule>;
    fn send_browser_link(
        &self,
        url: &str,
        cookie_source: Option<&crate::browsers::CookieSource>,
    ) -> SentLinkOutcome;
    /// Keeps what a page being sent shows, for Look for Files on This Page.
    fn keep_browser_page(&self, _page: SentPage) {}
    fn send_browser_stream(
        &self,
        _stream: BrowserStream,
        _browser: Option<String>,
    ) -> SentLinkOutcome {
        SentLinkOutcome::Nothing
    }
    fn send_browser_images(
        &self,
        _batch: BrowserImageBatch,
        _browser: Option<String>,
    ) -> SentImagesOutcome {
        SentImagesOutcome::default()
    }
    fn check_urls(&self, _urls: &[String]) -> super::PageCheck {
        super::PageCheck::default()
    }
    /// What the menu of a badge offers for the link behind it: nothing once it isn't in Tsundoku.
    fn link_actions(&self, _url: &str) -> Vec<super::LinkAction> {
        Vec::new()
    }
    fn run_link_action(&self, _url: &str, _action: super::LinkAction) -> Result<(), String> {
        Err("Tsundoku isn't ready".to_owned())
    }
    fn downloads_snapshot(&self) -> ExtensionDownloadsSnapshot {
        ExtensionDownloadsSnapshot::default()
    }
    fn control_download(&self, _control: ExtensionDownloadControl) -> Result<(), String> {
        Ok(())
    }
    fn show_extension_toast(&self, _toast: ExtensionToast) -> bool {
        false
    }
    /// A tab showed the name of a file whose page doesn't tell it to Tsundoku.
    fn name_file(&self, _named: &NamedFile) {}
    /// A browser's extension said hello, so what waited for that browser can go on.
    fn browser_connected(&self, browser: Option<&str>);
    /// Whether anything is set to use the browser's sign-ins: its extension then finds Tsundoku by itself.
    fn uses_sign_ins_of(&self, _browser: CookiesBrowser) -> bool {
        false
    }
}

trait FrameSender: Send + Sync {
    fn send_json(&self, value: &Value) -> bool;
}

impl<C> FrameSender for C
where
    C: Send + Sync + 'static,
    for<'a> &'a C: Write,
{
    fn send_json(&self, value: &Value) -> bool {
        write_frame(&mut &*self, value.to_string().as_bytes()).is_ok()
    }
}

struct PendingTake {
    offer: Offer,
    browser: Option<String>,
    size: u64,
    body: Option<ProbeBody>,
    previous: Option<PastDownload>,
    conn_id: u64,
}

#[derive(Clone)]
struct AdoptMeta {
    offer: Offer,
    browser: Option<String>,
    conn_id: u64,
}

#[derive(Default)]
struct TakeState {
    pending: HashMap<String, PendingTake>,
    closed_offers: VecDeque<String>,
}

#[derive(Default)]
struct UrlStatusPushState {
    generation: u64,
    scheduled: bool,
}

/// The app's end of every helper's connection.
pub struct Bridge {
    seen: SeenList,
    listener: Arc<dyn BridgeListener>,
    sink: Arc<dyn TakeSink>,
    client: Client,
    app_version: String,
    /// The version of the extension this app ships, for the extension to compare with its own.
    shipped_extension: Option<String>,
    last_file: PathBuf,
    /// Each browser's last connection, the latest first.
    known: Mutex<Vec<BrowserConnection>>,
    take: Mutex<TakeBrowserAction>,
    hold_rules: AtomicBool,
    custom_notifications: AtomicBool,
    appearance: Mutex<ExtensionAppearance>,
    progress_indicator: Mutex<ExtensionProgressIndicator>,
    subscribed_connections: Mutex<HashSet<u64>>,
    subscriber_pump_running: AtomicBool,
    open: AtomicUsize,
    next_conn_id: AtomicU64,
    next_question_id: AtomicU64,
    connections: Mutex<HashMap<u64, Arc<dyn FrameSender>>>,
    /// The browser each connection is from, once its helper said.
    connected_browsers: Mutex<HashMap<u64, String>>,
    /// What opens each browser, by its name, once its helper said.
    openers: Mutex<HashMap<String, String>>,
    pending_questions: Mutex<HashMap<String, mpsc::SyncSender<Value>>>,
    take_state: Mutex<TakeState>,
    adoptable: Mutex<VecDeque<(String, AdoptMeta)>>,
    picked_check: fn(&str, Option<&str>) -> bool,
    adopted_torrent_cleanup_delay: Duration,
    recycle_bin: Arc<dyn crate::torrents::RecycleBin>,
    url_status_debounce: Duration,
    url_status_push: Mutex<UrlStatusPushState>,
}

impl Bridge {
    /// A bridge keeping its last connection in `folder` (the data folder's `browser-extension`).
    pub fn new(
        folder: PathBuf,
        app_version: String,
        shipped_extension: Option<String>,
        take: TakeBrowserAction,
        listener: Arc<dyn BridgeListener>,
        sink: Arc<dyn TakeSink>,
    ) -> reqwest::Result<Arc<Self>> {
        let last_file = folder.join(LAST_CONNECTION_FILE);
        let known = fs::read(&last_file)
            .ok()
            .and_then(|kept| serde_json::from_slice(&kept).ok())
            .map_or_else(Vec::new, |kept| match kept {
                KeptConnections::Each(each) => each,
                KeptConnections::One(one) => vec![one],
            });
        Ok(Arc::new(Self {
            seen: SeenList::default(),
            listener,
            sink,
            client: look::client()?,
            app_version,
            shipped_extension,
            last_file,
            known: Mutex::new(known),
            take: Mutex::new(take),
            hold_rules: AtomicBool::new(false),
            custom_notifications: AtomicBool::new(false),
            appearance: Mutex::new(ExtensionAppearance::default()),
            progress_indicator: Mutex::new(ExtensionProgressIndicator::default()),
            subscribed_connections: Mutex::new(HashSet::new()),
            subscriber_pump_running: AtomicBool::new(false),
            open: AtomicUsize::new(0),
            next_conn_id: AtomicU64::new(1),
            next_question_id: AtomicU64::new(1),
            connections: Mutex::new(HashMap::new()),
            connected_browsers: Mutex::new(HashMap::new()),
            openers: Mutex::new(HashMap::new()),
            pending_questions: Mutex::new(HashMap::new()),
            take_state: Mutex::new(TakeState::default()),
            adoptable: Mutex::new(VecDeque::new()),
            picked_check: picked_folder::is_picked_folder,
            adopted_torrent_cleanup_delay: ADOPTED_TORRENT_CLEANUP_DELAY,
            recycle_bin: Arc::new(crate::torrents::SystemRecycleBin),
            url_status_debounce: URL_STATUS_DEBOUNCE,
            url_status_push: Mutex::new(UrlStatusPushState::default()),
        }))
    }

    #[cfg(test)]
    fn new_with_picked_check(
        folder: PathBuf,
        app_version: String,
        shipped_extension: Option<String>,
        take: TakeBrowserAction,
        listener: Arc<dyn BridgeListener>,
        sink: Arc<dyn TakeSink>,
        picked_check: fn(&str, Option<&str>) -> bool,
    ) -> reqwest::Result<Arc<Self>> {
        let mut bridge = Self::new(folder, app_version, shipped_extension, take, listener, sink)?;
        Arc::get_mut(&mut bridge)
            .expect("unique bridge")
            .picked_check = picked_check;
        Ok(bridge)
    }

    /// What the browser offered, newest first.
    pub fn seen(&self) -> Vec<SeenDownload> {
        self.seen.list()
    }

    /// Returns the `SeenDownload` and retained in-memory offer context for `id`, if still kept.
    pub fn seen_rule_context(&self, id: &str) -> Option<(SeenDownload, SeenRuleContext)> {
        self.seen.rule_context(id)
    }

    /// Clears the in-memory Seen in the Browser list and notifies the UI.
    pub fn clear_seen(&self) {
        self.seen.clear();
        self.listener.seen_cleared();
    }

    /// The last browser that said hello, kept across restarts.
    pub fn last_connection(&self) -> Option<BrowserConnection> {
        self.known
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .first()
            .cloned()
    }

    /// Every browser the extension has connected from, the latest first, kept across restarts.
    pub fn known_browsers(&self) -> Vec<KnownBrowser> {
        let connected = self
            .connected_browsers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        self.known
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|last| KnownBrowser {
                connected: connected
                    .values()
                    .any(|name| Some(name) == last.browser.as_ref()),
                last: last.clone(),
            })
            .collect()
    }

    /// What opens the browser named `name`: what its helper said, or how Windows usually finds it.
    pub fn opener_of(&self, name: &str) -> Option<String> {
        self.known
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|last| {
                last.browser
                    .as_deref()
                    .is_some_and(|browser| browser.eq_ignore_ascii_case(name))
            })
            .and_then(|last| last.opener.clone())
            // A program that moved since is looked for as usual.
            .filter(|opener| opener.starts_with("shell:") || Path::new(opener).is_file())
            .or_else(|| {
                let browser = crate::browsers::browser_named(name)?;
                crate::browsers::usual_opener(browser).map(str::to_owned)
            })
    }

    /// The connections from `browser`, one for each of its profiles the extension is in.
    fn connections_from(&self, is_it: impl Fn(&str) -> bool) -> Vec<Arc<dyn FrameSender>> {
        let from: Vec<u64> = self
            .connected_browsers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|(_, name)| is_it(name))
            .map(|(id, _)| *id)
            .collect();
        let connections = self
            .connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        from.iter()
            .filter_map(|id| connections.get(id).cloned())
            .collect()
    }

    /// Asks one extension something and waits for its answer, `COOKIES_WAIT` at most.
    fn ask(&self, sender: &dyn FrameSender, mut question: Value) -> Option<Value> {
        let id = format!("a{}", self.next_question_id.fetch_add(1, Ordering::SeqCst));
        question["id"] = id.clone().into();
        let (tx, rx) = mpsc::sync_channel(1);
        self.pending_questions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id.clone(), tx);
        let answer = sender
            .send_json(&question)
            .then(|| rx.recv_timeout(COOKIES_WAIT).ok())
            .flatten();
        self.pending_questions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&id);
        answer.filter(|answer| answer.get("refused").is_none_or(Value::is_null))
    }

    /// Whether a helper is connected now.
    pub fn is_connected(&self) -> bool {
        self.open.load(Ordering::SeqCst) > 0
    }

    /// What happens to a browser download no rule decides.
    pub fn default_action(&self) -> TakeBrowserAction {
        *self.take.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether browser downloads no rule decides reach Tsundoku, taken or adopted.
    pub fn take_enabled(&self) -> bool {
        self.default_action().allows_adopt()
    }

    /// Whether connected extensions should hold downloads (because global Take or a Take rule is active).
    pub fn hold_enabled(&self) -> bool {
        self.take_enabled() || self.hold_rules.load(Ordering::SeqCst)
    }

    /// Updates Take Browser Downloads and pushes `{ "type": "config", "take": ..., "hold": ... }`.
    pub fn set_take(&self, take: TakeBrowserAction) {
        *self.take.lock().unwrap_or_else(PoisonError::into_inner) = take;
        self.broadcast_config();
        self.listener.connections_changed();
    }

    /// Updates whether any enabled automatic rule explicitly takes browser downloads (`hold_rules`).
    pub fn set_rules_hold(&self, hold: bool) {
        let previous = self.hold_rules.swap(hold, Ordering::SeqCst);
        if previous != hold {
            self.broadcast_config();
            self.listener.connections_changed();
        }
    }

    /// Whether Tsundoku's custom stacking notification overlay is enabled for extension toasts.
    pub fn custom_notifications(&self) -> bool {
        self.custom_notifications.load(Ordering::SeqCst)
    }

    /// Updates whether connected extensions should route confirmations into Tsundoku's stacking overlay.
    pub fn set_custom_notifications(&self, enabled: bool) {
        let previous = self.custom_notifications.swap(enabled, Ordering::SeqCst);
        if previous != enabled {
            self.broadcast_config();
        }
    }

    /// Current theme and accent settings shared with connected browser extensions.
    pub fn appearance(&self) -> ExtensionAppearance {
        self.appearance
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Updates theme and accent settings and broadcasts `{ "type": "config", ... }` to connected extensions when changed.
    pub fn set_appearance(&self, appearance: ExtensionAppearance) {
        let mut guard = self
            .appearance
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if *guard == appearance {
            return;
        }
        *guard = appearance;
        drop(guard);
        self.broadcast_config();
    }

    /// Current aggregate progress indicator shared with connected extensions.
    pub fn download_progress(&self) -> ExtensionProgressIndicator {
        *self
            .progress_indicator
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Updates the toolbar progress indicator and broadcasts `{ "type": "downloadProgress", ... }` when changed.
    pub fn set_download_progress(&self, indicator: ExtensionProgressIndicator) {
        let mut guard = self
            .progress_indicator
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if *guard == indicator {
            return;
        }
        *guard = indicator;
        drop(guard);
        let msg = json!({
            "type": "downloadProgress",
            "progress": indicator,
        });
        let senders: Vec<Arc<dyn FrameSender>> = self
            .connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .cloned()
            .collect();
        for sender in senders {
            sender.send_json(&msg);
        }
    }

    fn broadcast_snapshot(&self, snapshot: &ExtensionDownloadsSnapshot) {
        let subscribed: Vec<u64> = self
            .subscribed_connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .copied()
            .collect();
        if subscribed.is_empty() {
            return;
        }
        let msg = json!({
            "type": "downloadsSnapshot",
            "snapshot": snapshot,
        });
        let senders: Vec<Arc<dyn FrameSender>> = {
            let guard = self
                .connections
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            subscribed
                .into_iter()
                .filter_map(|conn_id| guard.get(&conn_id).cloned())
                .collect()
        };
        for sender in senders {
            sender.send_json(&msg);
        }
    }

    fn start_subscriber_pump(self: &Arc<Self>, initial: ExtensionDownloadsSnapshot) {
        if self
            .subscriber_pump_running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        let bridge = Arc::clone(self);
        thread::spawn(move || {
            let mut last = initial;
            loop {
                thread::sleep(SUBSCRIBER_POLL_INTERVAL);
                let has_subscribers = !bridge
                    .subscribed_connections
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .is_empty();
                if !has_subscribers {
                    bridge
                        .subscriber_pump_running
                        .store(false, Ordering::SeqCst);
                    // Re-check once after releasing flag to avoid missing a concurrent subscriber.
                    let reappeared = !bridge
                        .subscribed_connections
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .is_empty();
                    if reappeared
                        && bridge
                            .subscriber_pump_running
                            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                            .is_ok()
                    {
                        continue;
                    }
                    break;
                }
                let next = bridge.sink.downloads_snapshot();
                if next != last {
                    bridge.broadcast_snapshot(&next);
                    last = next;
                }
            }
        });
    }

    #[cfg(test)]
    fn new_with_url_status_debounce(
        folder: PathBuf,
        app_version: String,
        shipped_extension: Option<String>,
        take: TakeBrowserAction,
        listener: Arc<dyn BridgeListener>,
        sink: Arc<dyn TakeSink>,
        debounce: Duration,
    ) -> reqwest::Result<Arc<Self>> {
        let mut bridge = Self::new(folder, app_version, shipped_extension, take, listener, sink)?;
        Arc::get_mut(&mut bridge)
            .expect("unique bridge")
            .url_status_debounce = debounce;
        Ok(bridge)
    }

    /// Signals connected browser extensions that Pending, Downloads, Torrents, or History changed.
    /// Rapid bursts coalesce behind a trailing debounce and do nothing when no extension is connected.
    pub fn notify_url_statuses_changed(self: &Arc<Self>) {
        if self
            .connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
        {
            return;
        }
        let mut state = self
            .url_status_push
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        state.generation = state.generation.wrapping_add(1);
        if state.scheduled {
            return;
        }
        state.scheduled = true;
        let mut seen_gen = state.generation;
        drop(state);

        let debounce = self.url_status_debounce;
        let weak = Arc::downgrade(self);
        thread::spawn(move || {
            loop {
                thread::sleep(debounce);
                let Some(bridge) = weak.upgrade() else {
                    return;
                };
                let revision = {
                    let mut state = bridge
                        .url_status_push
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    if state.generation != seen_gen {
                        seen_gen = state.generation;
                        continue;
                    }
                    state.scheduled = false;
                    state.generation
                };
                bridge.broadcast_url_statuses_changed(revision);
                return;
            }
        });
    }

    fn broadcast_url_statuses_changed(&self, revision: u64) {
        let senders: Vec<Arc<dyn FrameSender>> = self
            .connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .cloned()
            .collect();
        if senders.is_empty() {
            return;
        }
        let msg = json!({
            "type": "urlStatusesChanged",
            "revision": revision,
        });
        for sender in senders {
            sender.send_json(&msg);
        }
    }

    fn broadcast_config(&self) {
        let msg = json!({
            "type": "config",
            "take": self.take_enabled(),
            "hold": self.hold_enabled(),
            "customNotifications": self.custom_notifications(),
            "appearance": self.appearance(),
        });
        let senders: Vec<Arc<dyn FrameSender>> = self
            .connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .cloned()
            .collect();
        for sender in senders {
            sender.send_json(&msg);
        }
    }

    /// Listens on the pipe named `name` from a thread of its own, serving each helper on a thread of its own. Fails
    /// when the pipe can't be made (another copy has it).
    #[cfg(windows)]
    pub fn listen(self: &Arc<Self>, name: &str) -> io::Result<()> {
        let mut server = super::pipe::PipeServer::create(name)?;
        let bridge = Arc::clone(self);
        thread::spawn(move || {
            while let Ok(pipe) = server.accept() {
                let bridge = Arc::clone(&bridge);
                thread::spawn(move || bridge.serve(Arc::new(pipe)));
            }
        });
        Ok(())
    }

    /// Serves one helper's connection until it closes.
    pub fn serve<C>(self: &Arc<Self>, connection: Arc<C>)
    where
        C: Send + Sync + 'static,
        for<'a> &'a C: Read + Write,
    {
        let conn_id = self.next_conn_id.fetch_add(1, Ordering::SeqCst);
        let cloned = Arc::clone(&connection);
        let sender: Arc<dyn FrameSender> = cloned;
        self.connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(conn_id, sender);
        self.open.fetch_add(1, Ordering::SeqCst);
        self.listener.connections_changed();
        let mut browser = None;
        while let Ok(Some(message)) = read_frame(&mut &*connection) {
            let Ok(message) = serde_json::from_slice::<Value>(&message) else {
                continue;
            };
            self.handle(&message, &connection, conn_id, &mut browser);
        }
        self.connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&conn_id);
        self.connected_browsers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&conn_id);
        self.subscribed_connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&conn_id);
        self.take_state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pending
            .retain(|_, pending| pending.conn_id != conn_id);
        self.open.fetch_sub(1, Ordering::SeqCst);
        self.listener.connections_changed();
    }

    fn handle<C>(
        self: &Arc<Self>,
        message: &Value,
        connection: &Arc<C>,
        conn_id: u64,
        browser: &mut Option<String>,
    ) where
        C: Send + Sync + 'static,
        for<'a> &'a C: Read + Write,
    {
        if let Some(reply_to) = message.get("replyTo").and_then(Value::as_str) {
            let sender = self
                .pending_questions
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(reply_to);
            if let Some(sender) = sender {
                let _ = sender.send(message.clone());
            }
            return;
        }
        let id = message.get("id").cloned();
        let text = |name: &str| message.get(name).and_then(Value::as_str).map(str::to_owned);
        match message
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default()
        {
            "helper" => {
                *browser = text("browser");
                if let Some(name) = browser {
                    self.connected_browsers
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .insert(conn_id, name.clone());
                    if let Some(opener) = text("opener") {
                        self.openers
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .insert(name.clone(), opener);
                    }
                }
            }
            "hello" => {
                self.hello(message, browser.clone());
                let answer = json!({
                    "app": "Tsundoku",
                    "version": self.app_version,
                    "extension": self.shipped_extension,
                    "take": self.take_enabled(),
                    "hold": self.hold_enabled(),
                    "customNotifications": self.custom_notifications(),
                    "appearance": self.appearance(),
                    "progress": self.download_progress(),
                    "signIns": browser
                        .as_deref()
                        .and_then(crate::browsers::browser_named)
                        .is_some_and(|browser| self.sink.uses_sign_ins_of(browser)),
                });
                reply(connection, id, answer);
                self.sink.browser_connected(browser.as_deref());
            }
            "offer" => {
                let Some(offer) = message
                    .get("offer")
                    .cloned()
                    .and_then(|offer| serde_json::from_value::<Offer>(offer).ok())
                else {
                    reply(connection, id, json!({ "error": "not an offer" }));
                    return;
                };
                self.reopen_offer(&offer.id);
                let browser_name = browser.clone();
                if offer.via == OfferVia::Downloads
                    && let Some(path) = offer.path.as_deref()
                    && (self.picked_check)(path, browser_name.as_deref())
                {
                    self.changed(Some(self.seen.left_offer(
                        &offer,
                        LeftReason::PickedFolder,
                        now_ms(),
                    )));
                    debug_log::write(
                        Area::Browser,
                        format_args!(
                            "Left a download from {} to the browser: picked folder",
                            offer.file_site()
                        ),
                    );
                    reply(
                        connection,
                        id,
                        json!({
                            "take": false,
                            "match": false,
                            "reason": reason_in_words(&LeftReason::PickedFolder),
                            "status": Value::Null,
                            "ms": 0,
                        }),
                    );
                    return;
                }
                let default_action = self.default_action();
                let depends_on_size = self.sink.take_browser_depends_on_size();
                let pre_rule = self
                    .sink
                    .take_browser_rule(&offer, offer.size, offer.is_torrent());
                if !depends_on_size || offer.size.is_some() {
                    if let Some(rule) = &pre_rule
                        && rule.take_browser.leaves()
                    {
                        let reason = LeftReason::Rule {
                            rule: rule.rule,
                            name: rule.name.clone(),
                        };
                        self.changed(Some(self.seen.left_offer(&offer, reason.clone(), now_ms())));
                        debug_log::write(
                            Area::Browser,
                            format_args!(
                                "Left a download from {} to the browser: {}",
                                offer.file_site(),
                                reason_in_words(&reason)
                            ),
                        );
                        reply(
                            connection,
                            id,
                            json!({
                                "take": false,
                                "match": false,
                                "reason": reason_in_words(&reason),
                                "status": Value::Null,
                                "ms": 0,
                            }),
                        );
                        return;
                    }
                    if pre_rule
                        .as_ref()
                        .map_or(default_action, |rule| rule.take_browser)
                        .adopts()
                    {
                        let site = offer.file_site();
                        self.changed(Some(self.seen.offered(&offer, now_ms())));
                        self.remember_adoptable(
                            &offer.id,
                            AdoptMeta {
                                offer: Offer {
                                    headers: Vec::new(),
                                    ..offer.clone()
                                },
                                browser: browser_name.clone(),
                                conn_id,
                            },
                        );
                        if !offer.is_torrent()
                            && !offer.skip_duplicate
                            && let Some(previous) =
                                self.sink.find_browser_duplicate(&offer, offer.size)
                        {
                            self.insert_pending_take(PendingTake {
                                offer: offer.clone(),
                                browser: browser_name,
                                size: offer.size.unwrap_or(0),
                                body: None,
                                previous: Some(previous),
                                conn_id,
                            });
                            reply(
                                connection,
                                id,
                                json!({
                                    "take": true,
                                    "match": true,
                                    "duplicate": true,
                                    "reason": "the file",
                                    "status": Value::Null,
                                    "ms": 0,
                                }),
                            );
                            return;
                        }
                        debug_log::write(
                            Area::Browser,
                            format_args!(
                                "Waiting to adopt browser download from {site} once finished"
                            ),
                        );
                        reply(
                            connection,
                            id,
                            json!({
                                "take": false,
                                "match": false,
                                "adopt": true,
                                "torrent": offer.is_torrent(),
                                "reason": "adopting once finished",
                                "status": Value::Null,
                                "ms": 0,
                            }),
                        );
                        return;
                    }
                }
                let can_take = default_action.allows_adopt()
                    || self.hold_enabled()
                    || pre_rule
                        .as_ref()
                        .is_some_and(|r| r.take_browser.allows_adopt());
                // Noted at once, so what the browser says of it next finds it.
                self.changed(Some(self.seen.offered(&offer, now_ms())));
                if can_take {
                    // Register adopt metadata synchronously before spawning `looked()` so a fast-finishing
                    // `via: "downloads"` file that reports `browserFinished` before `probe` completes is still adopted.
                    self.remember_adoptable(
                        &offer.id,
                        AdoptMeta {
                            offer: Offer {
                                headers: Vec::new(),
                                ..offer.clone()
                            },
                            browser: browser_name.clone(),
                            conn_id,
                        },
                    );
                }
                let bridge = Arc::clone(self);
                let connection = Arc::clone(connection);
                // A look may take seconds: the next messages don't wait for it.
                thread::spawn(move || {
                    let answer =
                        bridge.looked(offer, default_action, can_take, browser_name, conn_id);
                    reply(&connection, id, answer);
                });
            }
            "decision" => {
                self.decision(message);
            }
            "isPickedFolder" => {
                let picked =
                    text("path").is_some_and(|path| (self.picked_check)(&path, browser.as_deref()));
                reply(connection, id, json!({ "picked": picked }));
            }
            "browserFinished" => {
                if let Some(offer_id) = text("offerId") {
                    let size = message.get("bytes").and_then(Value::as_u64);
                    let path = text("path");
                    let download_id = message.get("downloadId").and_then(Value::as_u64);
                    self.changed(
                        self.seen
                            .browser_ended(&offer_id, BrowserOutcome::Finished { size }),
                    );
                    self.maybe_adopt(&offer_id, path, size, download_id);
                }
            }
            "event" => self.event(message),
            "magnet" => {
                let url = text("url").unwrap_or_default();
                let page = text("page");
                let skip_duplicate = message
                    .get("skipDuplicate")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let (handled, reason) = self.handle_magnet(&url, page.as_deref(), skip_duplicate);
                reply(
                    connection,
                    id,
                    json!({ "handled": handled, "reason": reason }),
                );
            }
            "sendLink" => {
                let url = text("url").unwrap_or_default();
                let store_id = text("storeId");
                let browser_name = browser.clone();
                let contents = message
                    .get("contents")
                    .and_then(|value| serde_json::from_value::<SentPage>(value.clone()).ok());
                let bridge = Arc::clone(self);
                let connection = Arc::clone(connection);
                thread::spawn(move || {
                    if let Some(mut page) = contents {
                        page.url.clone_from(&url);
                        page.store_id.clone_from(&store_id);
                        page.browser.clone_from(&browser_name);
                        page.found.truncate(MOST_ITEMS);
                        bridge.sink.keep_browser_page(page);
                    }
                    let outcome =
                        bridge.handle_send_link(&url, browser_name.as_deref(), store_id.as_deref());
                    reply(&connection, id, json!({ "outcome": outcome }));
                });
            }
            "sendStream" => {
                let Some(stream) = message
                    .get("stream")
                    .cloned()
                    .and_then(|value| serde_json::from_value::<BrowserStream>(value).ok())
                else {
                    reply(connection, id, json!({ "error": "not a stream" }));
                    return;
                };
                let bridge = Arc::clone(self);
                let connection = Arc::clone(connection);
                let browser_name = browser.clone();
                thread::spawn(move || {
                    let outcome = bridge.handle_send_stream(stream, browser_name);
                    reply(&connection, id, json!({ "outcome": outcome }));
                });
            }
            "sendImages" => {
                let Some(mut batch) = message.get("batch").and_then(|value| {
                    serde_json::from_value::<BrowserImageBatch>(value.clone()).ok()
                }) else {
                    reply(connection, id, json!({ "error": "not an image batch" }));
                    return;
                };
                batch.images.truncate(MAX_SEND_IMAGES);
                let bridge = Arc::clone(self);
                let connection = Arc::clone(connection);
                let browser_name = browser.clone();
                thread::spawn(move || {
                    let outcome = bridge.handle_send_images(batch, browser_name);
                    reply(
                        &connection,
                        id,
                        json!({
                            "added": outcome.added,
                            "alreadyHere": outcome.already_here,
                            "packageId": outcome.package_id,
                        }),
                    );
                });
            }
            "checkUrls" => {
                let urls: Vec<String> = message
                    .get("urls")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| item.as_str().map(str::to_owned))
                            .take(super::MAX_CHECK_URLS)
                            .collect()
                    })
                    .unwrap_or_default();
                let bridge = Arc::clone(self);
                let connection = Arc::clone(connection);
                thread::spawn(move || {
                    let check = bridge.sink.check_urls(&urls);
                    reply(&connection, id, json!(check));
                });
            }
            "linkActions" | "linkAction" => {
                let url = message
                    .get("url")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let action = message
                    .get("action")
                    .cloned()
                    .and_then(|action| serde_json::from_value(action).ok());
                let bridge = Arc::clone(self);
                let connection = Arc::clone(connection);
                thread::spawn(move || {
                    let answer = match action {
                        None => json!({ "actions": bridge.sink.link_actions(&url) }),
                        Some(action) => match bridge.sink.run_link_action(&url, action) {
                            Ok(()) => json!({ "ok": true }),
                            Err(error) => json!({ "ok": false, "error": error }),
                        },
                    };
                    reply(&connection, id, answer);
                });
            }
            "downloadsSnapshot" => {
                let bridge = Arc::clone(self);
                let connection = Arc::clone(connection);
                thread::spawn(move || {
                    let snapshot = bridge.sink.downloads_snapshot();
                    reply(&connection, id, json!({ "snapshot": snapshot }));
                });
            }
            "subscribeDownloads" => {
                self.subscribed_connections
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(conn_id);
                let bridge = Arc::clone(self);
                let connection = Arc::clone(connection);
                thread::spawn(move || {
                    let snapshot = bridge.sink.downloads_snapshot();
                    if id.is_some() {
                        reply(&connection, id, json!({ "snapshot": snapshot }));
                    } else {
                        let msg = json!({
                            "type": "downloadsSnapshot",
                            "snapshot": snapshot,
                        });
                        connection.send_json(&msg);
                    }
                    bridge.start_subscriber_pump(snapshot);
                });
            }
            "unsubscribeDownloads" => {
                self.subscribed_connections
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(&conn_id);
                if id.is_some() {
                    reply(connection, id, json!({ "ok": true }));
                }
            }
            "controlDownload" => {
                let Some(control) = message.get("control").and_then(|value| {
                    serde_json::from_value::<ExtensionDownloadControl>(value.clone()).ok()
                }) else {
                    reply(
                        connection,
                        id,
                        json!({ "ok": false, "error": "invalid download control" }),
                    );
                    return;
                };
                let bridge = Arc::clone(self);
                let connection = Arc::clone(connection);
                thread::spawn(move || match bridge.sink.control_download(control) {
                    Ok(()) => {
                        let snapshot = bridge.sink.downloads_snapshot();
                        bridge.broadcast_snapshot(&snapshot);
                        reply(&connection, id, json!({ "ok": true, "snapshot": snapshot }));
                    }
                    Err(error) => {
                        reply(&connection, id, json!({ "ok": false, "error": error }));
                    }
                });
            }
            "showToast" => {
                let Some(toast) = message
                    .get("toast")
                    .cloned()
                    .and_then(|value| serde_json::from_value::<ExtensionToast>(value).ok())
                    .filter(|toast| !toast.title.trim().is_empty())
                else {
                    reply(connection, id, json!({ "shown": false }));
                    return;
                };
                let shown = self.custom_notifications() && self.sink.show_extension_toast(toast);
                reply(connection, id, json!({ "shown": shown }));
            }
            _ => {
                if id.is_some() {
                    reply(connection, id, json!({ "error": "unknown message" }));
                }
            }
        }
    }

    fn hello(&self, message: &Value, browser: Option<String>) {
        let engine = message.get("browser").and_then(|info| {
            let name = info.get("name").and_then(Value::as_str)?;
            let version = info
                .get("version")
                .and_then(Value::as_str)
                .unwrap_or_default();
            Some(format!("{name} {version}").trim().to_owned())
        });
        let text = |name: &str| message.get(name).and_then(Value::as_str).map(str::to_owned);
        let mode = text("mode").or_else(|| {
            message
                .get("enabled")
                .and_then(Value::as_bool)
                .map(|enabled| if enabled { "on" } else { "off" }.to_owned())
        });
        let opener = browser.as_ref().and_then(|browser| {
            self.openers
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(browser)
                .cloned()
        });
        let connection = BrowserConnection {
            opener,
            browser,
            engine,
            extension: text("extension"),
            mode,
            at: now_ms(),
        };
        debug_log::write(
            Area::Browser,
            format_args!(
                "{} connected, with the extension {} ({})",
                connection
                    .browser
                    .as_deref()
                    .or(connection.engine.as_deref())
                    .unwrap_or("A browser"),
                connection.extension.as_deref().unwrap_or("?"),
                connection.mode.as_deref().unwrap_or("?"),
            ),
        );
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        known.retain(|other| other.browser != connection.browser);
        known.insert(0, connection);
        if let Ok(kept) = serde_json::to_vec(&*known)
            && let Some(folder) = self.last_file.parent()
        {
            let _ = fs::create_dir_all(folder);
            let _ = write_atomically(&self.last_file, &kept);
        }
        drop(known);
        self.listener.connections_changed();
    }

    /// Probes an offer, keeps any live response or verified `.torrent` bytes when taking is possible, and answers
    /// the extension.
    fn looked(
        self: &Arc<Self>,
        offer: Offer,
        default_action: TakeBrowserAction,
        can_take: bool,
        browser: Option<String>,
        conn_id: u64,
    ) -> Value {
        let (look, mut body) =
            look::probe_with_torrent_check(&self.client, &offer, can_take, |bytes| {
                self.sink.is_valid_torrent(bytes)
            });
        let ms = u64::try_from(look.took.as_millis()).unwrap_or(u64::MAX);
        if let LookAnswer::File { size } = look.answer {
            let is_torrent = matches!(body, Some(ProbeBody::Torrent(_))) || offer.is_torrent();
            let rule = self.sink.take_browser_rule(&offer, Some(size), is_torrent);
            let action = rule
                .as_ref()
                .map_or(default_action, |rule| rule.take_browser);
            if action.adopts() {
                drop(body.take());
                let previous = if !is_torrent && !offer.skip_duplicate {
                    self.sink.find_browser_duplicate(&offer, Some(size))
                } else {
                    None
                };
                if let Some(previous) = previous {
                    self.insert_pending_take(PendingTake {
                        offer: offer.clone(),
                        browser,
                        size,
                        body: None,
                        previous: Some(previous),
                        conn_id,
                    });
                    self.changed(self.seen.looked(&offer.id, &look.answer));
                    return json!({
                        "take": true,
                        "match": true,
                        "duplicate": true,
                        "reason": "the file",
                        "status": look.status,
                        "ms": ms,
                    });
                }
                self.remember_adoptable(
                    &offer.id,
                    AdoptMeta {
                        offer: Offer {
                            headers: Vec::new(),
                            ..offer.clone()
                        },
                        browser,
                        conn_id,
                    },
                );
                self.changed(self.seen.looked(&offer.id, &look.answer));
                debug_log::write(
                    Area::Browser,
                    format_args!(
                        "Waiting to adopt browser download from {} once finished",
                        offer.file_site()
                    ),
                );
                return json!({
                    "take": false,
                    "match": false,
                    "adopt": true,
                    "torrent": is_torrent,
                    "reason": "adopting once finished",
                    "status": look.status,
                    "ms": ms,
                });
            }
            if !action.takes_actively() {
                drop(body.take());
                self.forget_adoptable(&offer.id);
                if let Some(rule) = rule {
                    let reason = LeftReason::Rule {
                        rule: rule.rule,
                        name: rule.name,
                    };
                    self.changed(
                        self.seen
                            .looked(&offer.id, &LookAnswer::Left(reason.clone())),
                    );
                    return json!({
                        "take": false,
                        "match": false,
                        "reason": reason_in_words(&reason),
                        "status": look.status,
                        "ms": ms,
                    });
                }
                self.changed(self.seen.looked(&offer.id, &look.answer));
                return json!({
                    "take": false,
                    "match": true,
                    "reason": "the file",
                    "status": look.status,
                    "ms": ms,
                });
            }
            let previous = if !is_torrent && !offer.skip_duplicate {
                self.sink.find_browser_duplicate(&offer, Some(size))
            } else {
                None
            };
            let is_duplicate = previous.is_some();
            if is_duplicate {
                drop(body.take());
            }
            self.insert_pending_take(PendingTake {
                offer: offer.clone(),
                browser,
                size,
                body,
                previous,
                conn_id,
            });
            self.changed(self.seen.looked(&offer.id, &look.answer));
            return json!({
                "take": true,
                "match": true,
                "duplicate": is_duplicate,
                "torrent": is_torrent,
                "reason": "the file",
                "status": look.status,
                "ms": ms,
            });
        }
        drop(body.take());
        self.changed(self.seen.looked(&offer.id, &look.answer));
        let reason = match &look.answer {
            LookAnswer::Left(reason) => reason_in_words(reason),
            LookAnswer::File { .. } => "the file".to_owned(),
        };
        json!({
            "take": default_action.takes_actively(),
            "match": false,
            "reason": reason,
            "status": look.status,
            "ms": ms,
        })
    }

    fn decision(self: &Arc<Self>, message: &Value) {
        let Some(offer_id) = message.get("offerId").and_then(Value::as_str) else {
            return;
        };
        let cancelled = message.get("cancelled").and_then(Value::as_bool) == Some(true);
        let answered = message.get("answered").and_then(Value::as_bool) == Some(true);
        let picked_folder = message.get("pickedFolder").and_then(Value::as_bool) == Some(true);
        let user_cancelled = message.get("userCancelled").and_then(Value::as_bool) == Some(true);
        let ms = message
            .get("ms")
            .and_then(Value::as_u64)
            .filter(|_| answered);
        let pending = {
            let mut state = self
                .take_state
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let removed = state.pending.remove(offer_id);
            state.closed_offers.retain(|id| id != offer_id);
            state.closed_offers.push_back(offer_id.to_owned());
            while state.closed_offers.len() > SEEN_KEPT {
                state.closed_offers.pop_front();
            }
            removed
        };
        let hold_ms = message
            .get("holdMs")
            .and_then(Value::as_u64)
            .or_else(|| {
                pending
                    .as_ref()
                    .map(|p| u64::try_from(p.offer.hold_duration().as_millis()).unwrap_or(u64::MAX))
            })
            .unwrap_or_else(|| u64::try_from(look::HOLD.as_millis()).unwrap_or(u64::MAX));

        if picked_folder {
            drop(pending);
            self.forget_adoptable(offer_id);
            self.changed(
                self.seen
                    .looked(offer_id, &LookAnswer::Left(LeftReason::PickedFolder)),
            );
            self.changed(self.seen.decided(offer_id, ms, hold_ms, false));
            return;
        }
        if user_cancelled {
            drop(pending);
            self.forget_adoptable(offer_id);
            self.changed(self.seen.browser_ended(offer_id, BrowserOutcome::Cancelled));
            self.changed(self.seen.decided(offer_id, ms, hold_ms, false));
            return;
        }

        if cancelled && let Some(pending) = pending {
            self.forget_adoptable(offer_id);
            let sink = Arc::clone(&self.sink);
            if let Some(previous) = pending.previous {
                let name = pending.offer.name.clone();
                let site = pending.offer.file_site();
                let downloaded_at = previous.downloaded_at;
                let taken = TakenDirect {
                    offer: pending.offer.clone(),
                    browser: pending.browser,
                    size: pending.size,
                    response: None,
                };
                self.changed(Some(self.seen.duplicate(
                    &pending.offer,
                    Some(pending.size),
                    downloaded_at,
                    now_ms(),
                )));
                self.changed(self.seen.decided(offer_id, ms, hold_ms, true));
                let listener = Arc::clone(&self.listener);
                thread::spawn(move || match sink.take_browser_duplicate(taken, previous) {
                    Ok(_) => {
                        listener.duplicate_caught(&name, downloaded_at);
                        debug_log::write(
                            Area::Browser,
                            format_args!(
                                "Sent duplicate browser download from {site} to Pending (downloaded before)"
                            ),
                        );
                    }
                    Err(error) => debug_log::write(
                        Area::Browser,
                        format_args!(
                            "Couldn't send duplicate download from {site} to Pending: {error}"
                        ),
                    ),
                });
                return;
            }
            match pending.body {
                Some(ProbeBody::Torrent(bytes)) => {
                    let name = pending.offer.name.clone();
                    let site = pending.offer.file_site();
                    let skip_duplicate = pending.offer.skip_duplicate;
                    thread::spawn(move || {
                        match sink.take_browser_torrent(&name, &bytes, None, skip_duplicate) {
                            Ok(true) => debug_log::write(
                                Area::Browser,
                                format_args!("Took a .torrent from {site} straight to Torrents"),
                            ),
                            Ok(false) => {}
                            Err(error) => debug_log::write(
                                Area::Browser,
                                format_args!("Couldn't add taken .torrent from {site}: {error}"),
                            ),
                        }
                    });
                }
                body => {
                    let response = match body {
                        Some(ProbeBody::Stream(resp)) => Some(resp),
                        _ => None,
                    };
                    let taken = TakenDirect {
                        offer: pending.offer,
                        browser: pending.browser,
                        size: pending.size,
                        response,
                    };
                    thread::spawn(move || {
                        if let Err(error) = sink.take_browser_download(taken) {
                            debug_log::write(
                                Area::Browser,
                                format_args!("Couldn't start taken browser download: {error}"),
                            );
                        }
                    });
                }
            }
            self.changed(self.seen.decided(offer_id, ms, hold_ms, true));
            return;
        }

        // Not cancelled: drop any held HTTP response immediately.
        drop(pending);
        self.changed(self.seen.decided(offer_id, ms, hold_ms, false));

        if message.get("browserFinished").and_then(Value::as_bool) == Some(true) {
            let bytes = message.get("bytes").and_then(Value::as_u64);
            let path = message
                .get("path")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let download_id = message.get("downloadId").and_then(Value::as_u64);
            self.changed(
                self.seen
                    .browser_ended(offer_id, BrowserOutcome::Finished { size: bytes }),
            );
            self.maybe_adopt(offer_id, path, bytes, download_id);
        }
    }

    fn handle_magnet(
        &self,
        url: &str,
        page: Option<&str>,
        skip_duplicate: bool,
    ) -> (bool, Option<String>) {
        let trimmed = url.trim();
        if !trimmed.to_ascii_lowercase().starts_with("magnet:") {
            return (false, None);
        }
        let rule = self.sink.take_browser_rule_for_magnet(trimmed, page);
        let should_take = rule
            .as_ref()
            .map(|r| r.take_browser.allows_adopt())
            .unwrap_or_else(|| self.take_enabled());
        if !should_take {
            if let Some(rule) = rule {
                let id = format!(
                    "m{}-{}",
                    now_ms(),
                    self.next_question_id.fetch_add(1, Ordering::SeqCst)
                );
                let name = magnet_display_name(trimmed);
                let reason = LeftReason::Rule {
                    rule: rule.rule,
                    name: rule.name,
                };
                let reason_text = reason_in_words(&reason);
                self.changed(Some(self.seen.not_offered(
                    id,
                    page.unwrap_or(trimmed),
                    name,
                    reason,
                    now_ms(),
                )));
                return (false, Some(reason_text));
            }
            return (false, None);
        }
        let site = page
            .and_then(host_of)
            .unwrap_or_else(|| "browser".to_owned());
        match self.sink.take_browser_magnet(trimmed, skip_duplicate) {
            Ok(true) => {
                let id = format!(
                    "m{}-{}",
                    now_ms(),
                    self.next_question_id.fetch_add(1, Ordering::SeqCst)
                );
                let name = magnet_display_name(trimmed);
                self.changed(Some(self.seen.taken_magnet(
                    id,
                    page.unwrap_or(""),
                    name,
                    now_ms(),
                )));
                debug_log::write(
                    Area::Browser,
                    format_args!("Added a magnet link from {site} straight to Torrents"),
                );
                (true, None)
            }
            Ok(false) => (false, None),
            Err(error) => {
                debug_log::write(
                    Area::Browser,
                    format_args!("Couldn't add magnet link from {site}: {error}"),
                );
                (false, None)
            }
        }
    }

    fn handle_send_link(
        &self,
        url: &str,
        browser_name: Option<&str>,
        store_id: Option<&str>,
    ) -> SentLinkOutcome {
        let trimmed = url.trim();
        let source = crate::browsers::normalize_container_id(store_id).and_then(|container| {
            let browser = browser_name.and_then(|raw| {
                let trimmed = raw.trim();
                crate::settings::CookiesBrowser::from_storage_str(trimmed).or_else(|| {
                    let lower = trimmed.to_ascii_lowercase();
                    if lower.contains("zen") {
                        Some(crate::settings::CookiesBrowser::Zen)
                    } else if lower.contains("librewolf") {
                        Some(crate::settings::CookiesBrowser::LibreWolf)
                    } else if lower.contains("floorp") {
                        Some(crate::settings::CookiesBrowser::Floorp)
                    } else if lower.contains("waterfox") {
                        Some(crate::settings::CookiesBrowser::Waterfox)
                    } else if lower.contains("firefox") {
                        Some(crate::settings::CookiesBrowser::Firefox)
                    } else {
                        None
                    }
                })
            });
            crate::browsers::CookieSource::from_parts(browser, None, Some(container.as_str()))
        });
        // A Chromium-based browser has no containers: its sign-in goes with the link when it has one for its site.
        let source = source.or_else(|| {
            let browser = browser_name
                .and_then(crate::browsers::browser_named)
                .filter(|browser| browser.is_chromium_family())?;
            let signed_in = self
                .cookies(browser, &crate::sites::sign_in_domains(trimmed))
                .iter()
                .any(|cookies| {
                    extension_sign_ins::is_signed_in(
                        trimmed,
                        cookies
                            .iter()
                            .map(|cookie| (&*cookie.domain, &*cookie.name)),
                    )
                });
            signed_in
                .then(|| crate::browsers::CookieSource::from_parts(Some(browser), None, None))
                .flatten()
        });
        let outcome = self.sink.send_browser_link(trimmed, source.as_ref());
        if matches!(
            outcome,
            SentLinkOutcome::Torrents | SentLinkOutcome::Pending
        ) {
            let id = format!(
                "s{}-{}",
                now_ms(),
                self.next_question_id.fetch_add(1, Ordering::SeqCst)
            );
            let name = sent_link_name(trimmed);
            self.changed(Some(self.seen.sent_link(id, trimmed, name, now_ms())));
        }
        outcome
    }

    fn handle_send_stream(
        &self,
        stream: BrowserStream,
        browser: Option<String>,
    ) -> SentLinkOutcome {
        let page_or_url = stream
            .page_url
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| stream.url.clone());
        let name = stream
            .page_title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                if stream.name.trim().is_empty() {
                    sent_link_name(&stream.url)
                } else {
                    stream.name.trim().to_owned()
                }
            });
        let outcome = self.sink.send_browser_stream(stream, browser);
        if matches!(
            outcome,
            SentLinkOutcome::Torrents | SentLinkOutcome::Pending
        ) {
            let id = format!(
                "v{}-{}",
                now_ms(),
                self.next_question_id.fetch_add(1, Ordering::SeqCst)
            );
            self.changed(Some(self.seen.sent_link(id, &page_or_url, name, now_ms())));
        }
        outcome
    }

    fn handle_send_images(
        &self,
        batch: BrowserImageBatch,
        browser: Option<String>,
    ) -> SentImagesOutcome {
        let page_or_url = batch
            .page_url
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| batch.images.first().map(|img| img.url.clone()))
            .unwrap_or_default();
        let page_title = batch
            .page_title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let outcome = self.sink.send_browser_images(batch, browser);
        if outcome.added > 0 {
            let count_label = if outcome.added == 1 {
                "1 image".to_owned()
            } else {
                format!("{} images", outcome.added)
            };
            let label = match page_title {
                Some(title) => format!("{title} ({count_label})"),
                None => count_label,
            };
            let id = format!(
                "i{}-{}",
                now_ms(),
                self.next_question_id.fetch_add(1, Ordering::SeqCst)
            );
            self.changed(Some(self.seen.sent_link(id, &page_or_url, label, now_ms())));
        }
        outcome
    }

    fn maybe_adopt(
        self: &Arc<Self>,
        offer_id: &str,
        path: Option<String>,
        size: Option<u64>,
        download_id: Option<u64>,
    ) {
        let Some(path) = path.filter(|path| !path.trim().is_empty()) else {
            return;
        };
        let Some(meta) = self.forget_adoptable(offer_id) else {
            return;
        };
        if (self.picked_check)(&path, meta.browser.as_deref()) {
            debug_log::write(
                Area::Browser,
                format_args!(
                    "Left a finished download from {} in its picked folder",
                    meta.offer.file_site()
                ),
            );
            return;
        }
        let bridge = Arc::clone(self);
        let offer_id = offer_id.to_owned();
        let is_torrent = meta.offer.is_torrent() || path.to_ascii_lowercase().ends_with(".torrent");
        thread::spawn(move || {
            let site = meta.offer.file_site();
            let rule = bridge.sink.take_browser_rule(&meta.offer, size, is_torrent);
            let should_take = rule
                .as_ref()
                .map(|r| r.take_browser.allows_adopt())
                .unwrap_or_else(|| bridge.take_enabled());
            if !should_take {
                if let Some(rule) = rule {
                    let reason = LeftReason::Rule {
                        rule: rule.rule,
                        name: rule.name,
                    };
                    bridge.changed(bridge.seen.looked(&offer_id, &LookAnswer::Left(reason)));
                }
                return;
            }
            let source_path = PathBuf::from(&path);
            if is_torrent {
                let Ok(bytes) = read_adopted_torrent(&source_path) else {
                    return;
                };
                if !bridge.sink.is_valid_torrent(&bytes) {
                    return;
                }
                let name = source_path
                    .file_name()
                    .map(|part| part.to_string_lossy().into_owned())
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| meta.offer.name.clone());
                match bridge.sink.take_browser_torrent(
                    &name,
                    &bytes,
                    Some(&source_path),
                    meta.offer.skip_duplicate,
                ) {
                    Ok(true) => {
                        bridge.changed(bridge.seen.adopted(&offer_id));
                        if let Some(download_id) = download_id {
                            bridge.send_erase_download(meta.conn_id, download_id);
                        }
                        bridge.send_adopted(meta.conn_id, &offer_id, &meta.offer, false, true);
                        debug_log::write(
                            Area::Browser,
                            format_args!("Adopted a finished .torrent from {site}"),
                        );
                        recycle_adopted_torrent(
                            &source_path,
                            bridge.adopted_torrent_cleanup_delay,
                            bridge.recycle_bin.as_ref(),
                        );
                    }
                    Ok(false) => {}
                    Err(error) => {
                        debug_log::write(
                            Area::Browser,
                            format_args!("Couldn't adopt .torrent from {site}: {error}"),
                        );
                    }
                }
                return;
            }
            if !meta.offer.skip_duplicate
                && let Some(previous) = bridge.sink.find_browser_duplicate(&meta.offer, size)
            {
                let downloaded_at = previous.downloaded_at;
                let name = meta.offer.name.clone();
                let taken = TakenDirect {
                    offer: meta.offer.clone(),
                    browser: meta.browser.clone(),
                    size: size.unwrap_or(0),
                    response: None,
                };
                match bridge.sink.take_browser_duplicate(taken, previous) {
                    Ok(_) => {
                        remove_adopted_file(&source_path);
                        bridge.changed(Some(bridge.seen.duplicate(
                            &meta.offer,
                            size,
                            downloaded_at,
                            now_ms(),
                        )));
                        if let Some(download_id) = download_id {
                            bridge.send_erase_download(meta.conn_id, download_id);
                        }
                        bridge.send_adopted(meta.conn_id, &offer_id, &meta.offer, true, false);
                        bridge.listener.duplicate_caught(&name, downloaded_at);
                        debug_log::write(
                            Area::Browser,
                            format_args!("Sent finished duplicate from {site} to Pending"),
                        );
                    }
                    Err(error) => {
                        debug_log::write(
                            Area::Browser,
                            format_args!(
                                "Couldn't send finished duplicate from {site} to Pending: {error}"
                            ),
                        );
                    }
                }
                return;
            }
            let adopted = AdoptedDirect {
                offer: meta.offer.clone(),
                browser: meta.browser,
                source_path,
                size,
            };
            match bridge.sink.adopt_browser_download(adopted) {
                Ok(true) => {
                    // The browser did download it, so its entry stays in the browser's list, though the file may have
                    // moved since.
                    bridge.changed(bridge.seen.adopted(&offer_id));
                    bridge.send_adopted(meta.conn_id, &offer_id, &meta.offer, false, false);
                    debug_log::write(
                        Area::Browser,
                        format_args!("Adopted a finished browser download from {site}"),
                    );
                }
                Ok(false) => {}
                Err(error) => {
                    debug_log::write(
                        Area::Browser,
                        format_args!("Couldn't adopt browser download from {site}: {error}"),
                    );
                }
            }
        });
    }

    fn remember_adoptable(&self, offer_id: &str, meta: AdoptMeta) {
        let mut adoptable = self
            .adoptable
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        adoptable.retain(|(id, _)| id != offer_id);
        adoptable.push_back((offer_id.to_owned(), meta));
        while adoptable.len() > SEEN_KEPT {
            adoptable.pop_front();
        }
    }

    fn forget_adoptable(&self, offer_id: &str) -> Option<AdoptMeta> {
        let mut adoptable = self
            .adoptable
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let pos = adoptable.iter().position(|(id, _)| id == offer_id)?;
        adoptable.remove(pos).map(|(_, meta)| meta)
    }

    fn reopen_offer(&self, offer_id: &str) {
        self.take_state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .closed_offers
            .retain(|id| id != offer_id);
    }

    fn insert_pending_take(self: &Arc<Self>, pending: PendingTake) {
        let id = pending.offer.id.clone();
        let conn_id = pending.conn_id;
        {
            let connections = self
                .connections
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if !connections.contains_key(&conn_id) {
                return;
            }
            let mut state = self
                .take_state
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if state.closed_offers.iter().any(|closed| closed == &id) {
                return;
            }
            state.pending.insert(id.clone(), pending);
        }
        let bridge = Arc::downgrade(self);
        thread::spawn(move || {
            thread::sleep(PENDING_TAKE_TIMEOUT);
            if let Some(bridge) = bridge.upgrade() {
                bridge
                    .take_state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .pending
                    .remove(&id);
            }
        });
    }

    fn send_to_connection(&self, conn_id: u64, payload: Value) {
        let sender = self
            .connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&conn_id)
            .cloned();
        if let Some(sender) = sender {
            sender.send_json(&payload);
        }
    }

    fn send_erase_download(&self, conn_id: u64, download_id: u64) {
        self.send_to_connection(
            conn_id,
            json!({ "type": "eraseDownload", "downloadId": download_id }),
        );
    }

    fn send_adopted(
        &self,
        conn_id: u64,
        offer_id: &str,
        offer: &Offer,
        duplicate: bool,
        torrent: bool,
    ) {
        self.send_to_connection(
            conn_id,
            json!({
                "type": "adopted",
                "offerId": offer_id,
                "name": offer.name,
                "url": offer.url,
                "firstUrl": offer.first_url,
                "page": offer.page,
                "duplicate": duplicate,
                "torrent": torrent,
            }),
        );
    }

    fn event(&self, message: &Value) {
        let data = message.get("data").cloned().unwrap_or(Value::Null);
        let text = |name: &str| data.get(name).and_then(Value::as_str).map(str::to_owned);
        match message
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
        {
            "notOffered" => {
                let (Some(id), Some(url)) = (text("id"), text("url")) else {
                    return;
                };
                let method = text("method").unwrap_or_else(|| "POST".to_owned());
                self.changed(Some(self.seen.not_offered(
                    id,
                    &url,
                    text("name").unwrap_or_default(),
                    LeftReason::Form { method },
                    now_ms(),
                )));
            }
            "filePages" => {
                let pages = data.get("pages").and_then(Value::as_array);
                for page in pages.into_iter().flatten().take(MOST_FILE_PAGES) {
                    let text = |name: &str| page.get(name).and_then(Value::as_str);
                    let (Some(url), Some(title)) = (text("url"), text("title")) else {
                        continue;
                    };
                    if let Some(named) = page_names::learn(url, title) {
                        debug_log::write(
                            Area::Browser,
                            format_args!("A tab named a file of {}", named.host.name()),
                        );
                        self.sink.name_file(&named);
                    }
                }
            }
            "browserInterrupted" => {
                if let Some(offer) = text("offerId") {
                    self.forget_adoptable(&offer);
                    let outcome = if text("error").as_deref() == Some(CANCELLED_BY_USER) {
                        BrowserOutcome::Cancelled
                    } else {
                        BrowserOutcome::Failed
                    };
                    self.changed(self.seen.browser_ended(&offer, outcome));
                }
            }
            "bypassed" => {
                let Some(url) = text("url") else {
                    return;
                };
                let id = text("id").unwrap_or_else(|| {
                    format!(
                        "b{}-{}",
                        now_ms(),
                        self.next_question_id.fetch_add(1, Ordering::SeqCst)
                    )
                });
                let name = text("name")
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| sent_link_name(&url));
                let size = data.get("size").and_then(Value::as_u64);
                let kind = text("mime").unwrap_or_default();
                let page = text("page");
                self.changed(Some(self.seen.bypassed(
                    id,
                    &url,
                    page.as_deref(),
                    name,
                    size,
                    kind,
                    now_ms(),
                )));
            }
            _ => {}
        }
    }

    fn changed(&self, download: Option<SeenDownload>) {
        if let Some(download) = download {
            self.listener.seen(&download);
        }
    }
}

impl BrowserCookies for Bridge {
    fn cookies_for(
        &self,
        url: &str,
        store_id: Option<&str>,
        browser: Option<&str>,
    ) -> Option<String> {
        let senders = match browser {
            Some(browser) => self.connections_from(|name| name.eq_ignore_ascii_case(browser)),
            None => self
                .connections
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .values()
                .cloned()
                .collect(),
        };
        let question = json!({ "type": "getCookies", "url": url, "storeId": store_id });
        // Only the profile the download came from answers: the others were never offered it.
        let reply = senders
            .iter()
            .find_map(|sender| self.ask(sender.as_ref(), question.clone()))?;
        let pairs: Vec<String> = reply
            .get("cookies")
            .and_then(Value::as_array)?
            .iter()
            .filter_map(|cookie| {
                let name = cookie.get("name")?.as_str()?;
                let value = cookie.get("value")?.as_str()?;
                (!name.is_empty()).then(|| format!("{name}={value}"))
            })
            .collect();
        Some(pairs.join("; "))
    }
}

/// A cookie as the extension gives it, whole.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AnsweredCookie {
    domain: String,
    #[serde(default)]
    host_only: bool,
    #[serde(default)]
    path: String,
    #[serde(default)]
    secure: bool,
    #[serde(default)]
    http_only: bool,
    /// In seconds since 1970; none for one that ends with the browser.
    #[serde(default)]
    expiration_date: Option<f64>,
    name: String,
    value: String,
}

impl ExtensionSignIns for Bridge {
    fn has_extension(&self, browser: CookiesBrowser) -> bool {
        let is_it = |name: &str| crate::browsers::browser_named(name) == Some(browser);
        self.known
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .any(|last| last.browser.as_deref().is_some_and(is_it))
    }

    fn is_open(&self, browser: CookiesBrowser) -> bool {
        !self
            .connections_from(|name| crate::browsers::browser_named(name) == Some(browser))
            .is_empty()
    }

    fn cookies(&self, browser: CookiesBrowser, domains: &[String]) -> Vec<Vec<SiteCookie>> {
        self.connections_from(|name| crate::browsers::browser_named(name) == Some(browser))
            .iter()
            .filter_map(|sender| {
                let question = json!({ "type": "getSiteCookies", "domains": domains });
                let mut answer = self.ask(sender.as_ref(), question)?;
                serde_json::from_value::<Vec<AnsweredCookie>>(answer["cookies"].take()).ok()
            })
            .map(|cookies| {
                cookies
                    .into_iter()
                    .map(|cookie| SiteCookie {
                        include_subdomains: !cookie.host_only,
                        domain: cookie.domain,
                        path: cookie.path,
                        secure: cookie.secure,
                        expires: cookie.expiration_date.map_or(0, |seconds| seconds as i64),
                        name: cookie.name,
                        value: cookie.value,
                        http_only: cookie.http_only,
                    })
                    .collect()
            })
            .collect()
    }
}

/// Answers a question, naming it as the extension expects (`replyTo`).
fn reply<C>(connection: &Arc<C>, id: Option<Value>, answer: Value)
where
    for<'a> &'a C: Write,
{
    let Some(id) = id else {
        return;
    };
    let mut answer = answer;
    if let Some(fields) = answer.as_object_mut() {
        fields.insert("replyTo".to_owned(), id);
    }
    // The helper may have left meanwhile: nothing to answer then.
    let _ = write_frame(&mut &**connection, answer.to_string().as_bytes());
}

pub fn magnet_display_name(magnet: &str) -> String {
    Url::parse(magnet)
        .ok()
        .and_then(|url| {
            url.query_pairs()
                .find(|(key, value)| key == "dn" && !value.trim().is_empty())
                .map(|(_, value)| value.into_owned())
        })
        .unwrap_or_else(|| "Magnet Link".to_owned())
}

fn sent_link_name(url: &str) -> String {
    if url.trim().to_ascii_lowercase().starts_with("magnet:") {
        return magnet_display_name(url);
    }
    Url::parse(url)
        .ok()
        .and_then(|parsed| {
            parsed
                .path_segments()
                .and_then(|mut segments| segments.rfind(|seg| !seg.is_empty()))
                .map(crate::hosts::percent_decode)
                .filter(|seg| !seg.trim().is_empty())
                .or_else(|| parsed.host_str().map(str::to_owned))
        })
        .unwrap_or_else(|| url.to_owned())
}

fn read_adopted_torrent(path: &Path) -> Result<Vec<u8>, String> {
    for attempt in 0..20 {
        if let Ok(metadata) = fs::metadata(path)
            && metadata.is_file()
            && metadata.len() <= MAX_FILE_BYTES
            && let Ok(bytes) = fs::read(path)
            && bytes.len() as u64 == metadata.len()
        {
            return Ok(bytes);
        }
        if attempt < 19 {
            thread::sleep(Duration::from_millis(100));
        }
    }
    Err("couldn't read finished .torrent file".to_owned())
}

fn recycle_adopted_torrent(
    path: &Path,
    delay: Duration,
    recycle_bin: &dyn crate::torrents::RecycleBin,
) {
    if !delay.is_zero() {
        thread::sleep(delay);
    }
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |part| part.to_string_lossy().into_owned(),
    );
    for attempt in 0..20 {
        if !path.exists() {
            return;
        }
        match recycle_bin.recycle(path) {
            Ok(()) => {
                debug_log::write(
                    Area::Browser,
                    format_args!("Moved adopted .torrent {name} to the Recycle Bin"),
                );
                return;
            }
            Err(error)
                if attempt < 19 && crate::torrents::is_retryable_recycle_error(&error, path) =>
            {
                thread::sleep(Duration::from_millis(100));
            }
            Err(error) => {
                debug_log::write(
                    Area::Browser,
                    format_args!(
                        "Couldn't move adopted .torrent {name} to the Recycle Bin: {error}"
                    ),
                );
                return;
            }
        }
    }
}

fn remove_adopted_file(path: &Path) {
    for attempt in 0..20 {
        if !path.exists() {
            return;
        }
        match fs::remove_file(path) {
            Ok(()) => return,
            Err(error)
                if attempt < 19
                    && (error.kind() == io::ErrorKind::PermissionDenied
                        || matches!(error.raw_os_error(), Some(32 | 33))) =>
            {
                thread::sleep(Duration::from_millis(100));
            }
            Err(_) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::{TcpListener, TcpStream};
    use std::time::{Duration, Instant};

    use super::*;
    use crate::browser::SeenVerdict;
    use crate::hosts::test_server::{Reply, TestServer};

    #[derive(Default)]
    struct Heard {
        seen: Mutex<Vec<SeenDownload>>,
        duplicates: Mutex<Vec<(String, i64)>>,
        cleared: AtomicUsize,
        changes: AtomicUsize,
    }

    impl BridgeListener for Heard {
        fn seen(&self, download: &SeenDownload) {
            self.seen.lock().unwrap().push(download.clone());
        }
        fn seen_cleared(&self) {
            self.cleared.fetch_add(1, Ordering::SeqCst);
        }
        fn duplicate_caught(&self, name: &str, downloaded_at: i64) {
            self.duplicates
                .lock()
                .unwrap()
                .push((name.to_owned(), downloaded_at));
        }
        fn connections_changed(&self) {
            self.changes.fetch_add(1, Ordering::SeqCst);
        }
    }

    type RecordedTorrent = (String, Vec<u8>, Option<PathBuf>, bool);

    #[derive(Default)]
    struct TestSink {
        taken: Mutex<Vec<TakenDirect>>,
        taken_duplicates: Mutex<Vec<(TakenDirect, PastDownload)>>,
        duplicate_match: Mutex<Option<PastDownload>>,
        adopted: Mutex<Vec<AdoptedDirect>>,
        torrents: Mutex<Vec<RecordedTorrent>>,
        magnets: Mutex<Vec<(String, bool)>>,
        rule_decision: Mutex<Option<TakeBrowserRule>>,
        rule_decision_for_size: Mutex<Option<(u64, TakeBrowserRule)>>,
        depends_on_size: AtomicBool,
        magnet_rule: Mutex<Option<TakeBrowserRule>>,
        sent_links: Mutex<Vec<(String, Option<crate::browsers::CookieSource>)>>,
        sent_streams: Mutex<Vec<(BrowserStream, Option<String>)>>,
        sent_images: Mutex<Vec<(BrowserImageBatch, Option<String>)>>,
        downloads_snapshot_state: Mutex<ExtensionDownloadsSnapshot>,
        download_controls: Mutex<Vec<ExtensionDownloadControl>>,
        extension_toasts: Mutex<Vec<ExtensionToast>>,
        send_outcome: Mutex<Option<SentLinkOutcome>>,
        pages: Mutex<Vec<SentPage>>,
        url_statuses: Mutex<HashMap<String, super::super::UrlStatus>>,
        connected: AtomicUsize,
        named: Mutex<Vec<NamedFile>>,
    }

    impl TakeSink for TestSink {
        fn name_file(&self, named: &NamedFile) {
            self.named.lock().unwrap().push(named.clone());
        }
        fn take_browser_download(&self, taken: TakenDirect) -> Result<i64, String> {
            self.taken.lock().unwrap().push(taken);
            Ok(1)
        }
        fn take_browser_duplicate(
            &self,
            taken: TakenDirect,
            previous: PastDownload,
        ) -> Result<i64, String> {
            self.taken_duplicates
                .lock()
                .unwrap()
                .push((taken, previous));
            Ok(2)
        }
        fn find_browser_duplicate(
            &self,
            _offer: &Offer,
            _size: Option<u64>,
        ) -> Option<PastDownload> {
            self.duplicate_match.lock().unwrap().clone()
        }
        fn adopt_browser_download(&self, adopted: AdoptedDirect) -> Result<bool, String> {
            self.adopted.lock().unwrap().push(adopted);
            Ok(true)
        }
        fn is_valid_torrent(&self, bytes: &[u8]) -> bool {
            bytes.starts_with(b"d4:info")
        }
        fn take_browser_torrent(
            &self,
            name: &str,
            bytes: &[u8],
            source_path: Option<&Path>,
            skip_duplicate: bool,
        ) -> Result<bool, String> {
            self.torrents.lock().unwrap().push((
                name.to_owned(),
                bytes.to_vec(),
                source_path.map(Path::to_path_buf),
                skip_duplicate,
            ));
            Ok(true)
        }
        fn take_browser_magnet(&self, link: &str, skip_duplicate: bool) -> Result<bool, String> {
            self.magnets
                .lock()
                .unwrap()
                .push((link.to_owned(), skip_duplicate));
            Ok(true)
        }
        fn take_browser_rule(
            &self,
            _offer: &Offer,
            size: Option<u64>,
            _is_torrent: bool,
        ) -> Option<TakeBrowserRule> {
            if let Some((limit, rule)) = self.rule_decision_for_size.lock().unwrap().clone() {
                return size.filter(|bytes| *bytes < limit).map(|_| rule);
            }
            self.rule_decision.lock().unwrap().clone()
        }
        fn take_browser_depends_on_size(&self) -> bool {
            self.depends_on_size.load(Ordering::SeqCst)
        }
        fn take_browser_rule_for_magnet(
            &self,
            _link: &str,
            _page: Option<&str>,
        ) -> Option<TakeBrowserRule> {
            self.magnet_rule.lock().unwrap().clone()
        }
        fn keep_browser_page(&self, page: SentPage) {
            self.pages.lock().unwrap().push(page);
        }

        fn send_browser_link(
            &self,
            url: &str,
            cookie_source: Option<&crate::browsers::CookieSource>,
        ) -> SentLinkOutcome {
            self.sent_links
                .lock()
                .unwrap()
                .push((url.to_owned(), cookie_source.cloned()));
            self.send_outcome
                .lock()
                .unwrap()
                .unwrap_or(SentLinkOutcome::Pending)
        }
        fn send_browser_stream(
            &self,
            stream: BrowserStream,
            browser: Option<String>,
        ) -> SentLinkOutcome {
            self.sent_streams.lock().unwrap().push((stream, browser));
            self.send_outcome
                .lock()
                .unwrap()
                .unwrap_or(SentLinkOutcome::Pending)
        }
        fn send_browser_images(
            &self,
            batch: BrowserImageBatch,
            browser: Option<String>,
        ) -> SentImagesOutcome {
            let added = u32::try_from(batch.images.len()).unwrap_or(0);
            self.sent_images.lock().unwrap().push((batch, browser));
            SentImagesOutcome {
                added,
                already_here: 0,
                package_id: Some(7),
            }
        }
        fn link_actions(&self, _url: &str) -> Vec<super::super::LinkAction> {
            vec![
                super::super::LinkAction::ShowInFolder,
                super::super::LinkAction::OpenInApp,
            ]
        }
        fn run_link_action(
            &self,
            _url: &str,
            action: super::super::LinkAction,
        ) -> Result<(), String> {
            match action {
                super::super::LinkAction::OpenInApp => Ok(()),
                _ => Err("Not running".to_owned()),
            }
        }
        fn check_urls(&self, urls: &[String]) -> super::super::PageCheck {
            let map = self.url_statuses.lock().unwrap();
            super::super::PageCheck {
                statuses: urls
                    .iter()
                    .filter_map(|url| map.get(url).map(|status| (url.clone(), *status)))
                    .collect(),
                works: HashMap::from([(urls[0].clone(), "example:done".to_owned())]),
                marks: HashMap::from([(
                    urls[1].clone(),
                    super::super::LinkMark {
                        state: super::super::LinkState::NeedsYou,
                        progress: None,
                        partly: None,
                    },
                )]),
                creators: HashMap::new(),
                followed: HashSet::from(["someone".to_owned()]),
                ..super::super::PageCheck::default()
            }
        }
        fn downloads_snapshot(&self) -> ExtensionDownloadsSnapshot {
            self.downloads_snapshot_state.lock().unwrap().clone()
        }
        fn control_download(&self, control: ExtensionDownloadControl) -> Result<(), String> {
            self.download_controls.lock().unwrap().push(control);
            Ok(())
        }
        fn show_extension_toast(&self, toast: ExtensionToast) -> bool {
            self.extension_toasts.lock().unwrap().push(toast);
            true
        }
        fn browser_connected(&self, _browser: Option<&str>) {
            self.connected.fetch_add(1, Ordering::SeqCst);
        }
    }

    struct FakeRecycleBin {
        recycled: Mutex<Vec<PathBuf>>,
        attempts: AtomicUsize,
        fail_first: AtomicUsize,
    }

    impl FakeRecycleBin {
        fn new(fail_first: usize) -> Self {
            Self {
                recycled: Mutex::new(Vec::new()),
                attempts: AtomicUsize::new(0),
                fail_first: AtomicUsize::new(fail_first),
            }
        }
    }

    impl crate::torrents::RecycleBin for FakeRecycleBin {
        fn recycle(&self, path: &Path) -> io::Result<()> {
            let attempt = self.attempts.fetch_add(1, Ordering::SeqCst);
            let remaining = self.fail_first.load(Ordering::SeqCst);
            if attempt < remaining {
                return Err(io::Error::other("the Recycle Bin refused them (0x20)"));
            }
            fs::remove_file(path)?;
            self.recycled.lock().unwrap().push(path.to_path_buf());
            Ok(())
        }
    }

    fn connected_with(
        folder: &std::path::Path,
        take: TakeBrowserAction,
        picked_check: fn(&str, Option<&str>) -> bool,
    ) -> (Arc<Bridge>, Arc<Heard>, Arc<TestSink>, TcpStream) {
        let heard = Arc::new(Heard::default());
        let sink = Arc::new(TestSink::default());
        let mut bridge = Bridge::new_with_picked_check(
            folder.to_path_buf(),
            "0.2.106".to_owned(),
            Some("0.2.0".to_owned()),
            take,
            Arc::clone(&heard) as Arc<dyn BridgeListener>,
            Arc::clone(&sink) as Arc<dyn TakeSink>,
            picked_check,
        )
        .unwrap();
        let inner = Arc::get_mut(&mut bridge).expect("unique bridge");
        inner.adopted_torrent_cleanup_delay = Duration::ZERO;
        inner.recycle_bin = Arc::new(FakeRecycleBin::new(0));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let helper = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (app_end, _) = listener.accept().unwrap();
        let serving = Arc::clone(&bridge);
        thread::spawn(move || serving.serve(Arc::new(app_end)));
        helper
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        (bridge, heard, sink, helper)
    }

    /// A bridge serving one connection over the loopback address, as the pipe would, and the helper's end of it.
    fn connected(
        folder: &std::path::Path,
        take: TakeBrowserAction,
    ) -> (Arc<Bridge>, Arc<Heard>, Arc<TestSink>, TcpStream) {
        connected_with(folder, take, |_, _| false)
    }

    fn send(helper: &TcpStream, message: Value) {
        write_frame(&mut &*helper, message.to_string().as_bytes()).unwrap();
    }

    fn answer(helper: &TcpStream) -> Value {
        let message = read_frame(&mut &*helper).unwrap().unwrap();
        serde_json::from_slice(&message).unwrap()
    }

    fn wait_for(what: impl Fn() -> bool) {
        let until = Instant::now() + Duration::from_secs(10);
        while !what() {
            assert!(Instant::now() < until, "never happened");
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn offer(id: &str, url: &str, size: u64) -> Value {
        json!({
            "id": id, "via": "headers", "url": url, "firstUrl": url, "name": "file.zip", "size": size,
            "kind": "application/zip", "why": "attachment", "page": "https://example.com/post", "frame": "main_frame",
            "storeId": "firefox-default", "headers": [{ "name": "Cookie", "value": "a=1" }],
        })
    }

    #[test]
    fn greets_looks_and_notes_what_the_browser_did() {
        let folder = tempfile::tempdir().unwrap();
        let server = TestServer::start(|request| match request.path.as_str() {
            "/file.zip" => Reply::new(200, vec![1u8; 300]).with("Content-Type", "application/zip"),
            _ => Reply::new(410, "Gone"),
        });
        let (bridge, heard, sink, helper) = connected(folder.path(), TakeBrowserAction::Leave);
        wait_for(|| bridge.is_connected());

        send(&helper, json!({ "type": "helper", "browser": "Zen" }));
        send(
            &helper,
            json!({ "id": "e1", "type": "hello", "extension": "0.2.0", "enabled": true,
                    "browser": { "name": "Firefox", "version": "161.0.1" } }),
        );
        let greeting = answer(&helper);
        assert_eq!(greeting["replyTo"], "e1");
        assert_eq!(greeting["version"], "0.2.106");
        assert_eq!(greeting["extension"], "0.2.0");
        assert_eq!(greeting["take"], false);
        wait_for(|| sink.connected.load(Ordering::SeqCst) == 1);
        let last = bridge.last_connection().unwrap();
        assert_eq!(last.browser.as_deref(), Some("Zen"));
        assert_eq!(last.engine.as_deref(), Some("Firefox 161.0.1"));
        assert_eq!(last.mode.as_deref(), Some("on"));

        send(
            &helper,
            json!({ "id": "e2", "type": "offer", "offer": offer("o1", &server.url("/file.zip"), 300) }),
        );
        let verdict = answer(&helper);
        assert_eq!(verdict["replyTo"], "e2");
        assert_eq!(verdict["take"], false);
        assert_eq!(verdict["match"], true);
        assert_eq!(verdict["status"], 200);
        send(
            &helper,
            json!({ "id": "e3", "type": "offer", "offer": offer("o2", &server.url("/once"), 300) }),
        );
        let refused = answer(&helper);
        assert_eq!(refused["match"], false);
        assert_eq!(refused["reason"], "refused (410)");

        send(
            &helper,
            json!({ "type": "decision", "offerId": "o1", "cancelled": false, "answered": true, "ms": 40 }),
        );
        send(
            &helper,
            json!({ "type": "browserFinished", "offerId": "o1", "bytes": 300 }),
        );
        send(
            &helper,
            json!({ "type": "event", "name": "browserInterrupted", "data": { "offerId": "o2", "error": "USER_CANCELED" } }),
        );
        send(
            &helper,
            json!({ "type": "event", "name": "notOffered",
                    "data": { "id": "n1", "url": "https://forms.example.org/send", "name": "answer.pdf", "method": "POST" } }),
        );
        wait_for(|| bridge.seen().len() == 3 && bridge.seen()[2].browser.is_some());
        let seen = bridge.seen();
        assert_eq!(seen[0].id, "n1");
        assert_eq!(
            seen[0].verdict,
            SeenVerdict::Left {
                reason: LeftReason::Form {
                    method: "POST".to_owned()
                }
            }
        );
        assert_eq!(seen[1].id, "o2");
        assert_eq!(seen[1].browser, Some(BrowserOutcome::Cancelled));
        assert_eq!(seen[2].id, "o1");
        assert_eq!(seen[2].verdict, SeenVerdict::WouldTake);
        assert_eq!(seen[2].answered_in, Some(40));
        assert_eq!(
            seen[2].browser,
            Some(BrowserOutcome::Finished { size: Some(300) })
        );
        assert!(!heard.seen.lock().unwrap().is_empty());

        // Unknown questions are answered, so the extension doesn't wait.
        send(&helper, json!({ "id": "e9", "type": "whatever" }));
        assert_eq!(answer(&helper)["error"], "unknown message");

        // The helper leaves: not connected, and the last browser is kept for the next start.
        drop(helper);
        wait_for(|| !bridge.is_connected());
        let kept = Bridge::new(
            folder.path().to_path_buf(),
            "0.2.106".to_owned(),
            None,
            TakeBrowserAction::Leave,
            Arc::new(Heard::default()),
            Arc::new(TestSink::default()),
        )
        .unwrap();
        assert_eq!(kept.last_connection(), Some(last));
        assert!(kept.seen().is_empty(), "Seen is never kept");
        let written = fs::read_to_string(folder.path().join(LAST_CONNECTION_FILE)).unwrap();
        assert!(!written.contains("a=1"), "{written}");
        assert!(heard.changes.load(Ordering::SeqCst) >= 3);
    }

    #[test]
    fn takes_adopts_and_asks_cookies_when_take_is_on() {
        let folder = tempfile::tempdir().unwrap();
        let server = TestServer::start(|request| match request.path.as_str() {
            "/take.zip" => {
                Reply::new(200, b"zip-body".to_vec()).with("Content-Type", "application/zip")
            }
            "/once.zip" => Reply::new(410, "Gone"),
            _ => Reply::new(404, "Missing"),
        });
        let (bridge, _, sink, helper) = connected(folder.path(), TakeBrowserAction::Take);
        wait_for(|| bridge.is_connected());

        // 1. Taken download hands live response to sink and marks SeenVerdict::Taken.
        send(
            &helper,
            json!({ "id": "e1", "type": "offer", "offer": offer("o-take", &server.url("/take.zip"), 8) }),
        );
        let verdict = answer(&helper);
        assert_eq!(verdict["take"], true);
        assert_eq!(verdict["match"], true);
        send(
            &helper,
            json!({ "type": "decision", "offerId": "o-take", "cancelled": true, "answered": true, "ms": 35, "holdMs": 3000 }),
        );
        wait_for(|| sink.taken.lock().unwrap().len() == 1);
        assert!(sink.taken.lock().unwrap()[0].response.is_some());
        wait_for(|| {
            bridge
                .seen()
                .iter()
                .any(|entry| entry.id == "o-take" && entry.verdict == SeenVerdict::Taken)
        });

        // 2. Refusal finished by browser is adopted, and its entry stays in the browser's list.
        send(
            &helper,
            json!({ "id": "e2", "type": "offer", "offer": offer("o-refuse", &server.url("/once.zip"), 128) }),
        );
        let refused = answer(&helper);
        assert_eq!(refused["match"], false);
        send(
            &helper,
            json!({ "type": "decision", "offerId": "o-refuse", "cancelled": false, "answered": true, "ms": 20, "holdMs": 3000 }),
        );
        send(
            &helper,
            json!({ "type": "browserFinished", "offerId": "o-refuse", "downloadId": 77, "path": r"C:\Downloads\once.zip", "bytes": 128 }),
        );
        let adopted = answer(&helper);
        assert_eq!(adopted["type"], "adopted");
        assert_eq!(adopted["offerId"], "o-refuse");
        assert_eq!(adopted["duplicate"], false);
        wait_for(|| sink.adopted.lock().unwrap().len() == 1);
        wait_for(|| {
            bridge
                .seen()
                .iter()
                .any(|entry| entry.id == "o-refuse" && entry.verdict == SeenVerdict::Adopted)
        });

        // 3. set_take broadcasts live config update.
        bridge.set_take(TakeBrowserAction::Leave);
        let config = answer(&helper);
        assert_eq!(config["type"], "config");
        assert_eq!(config["take"], false);

        // 4. BrowserCookies asks extension over the connection.
        let cookie_bridge = Arc::clone(&bridge);
        let handle = thread::spawn(move || {
            cookie_bridge.cookies_for(
                "https://example.com/file.zip",
                Some("firefox-default"),
                None,
            )
        });
        let question = answer(&helper);
        assert_eq!(question["type"], "getCookies");
        assert_eq!(question["url"], "https://example.com/file.zip");
        send(
            &helper,
            json!({ "replyTo": question["id"], "cookies": [{ "name": "sid", "value": "xyz" }], "refused": null }),
        );
        assert_eq!(handle.join().unwrap().as_deref(), Some("sid=xyz"));
    }

    #[test]
    fn picked_folder_headers_refusal_is_never_adopted() {
        let folder = tempfile::tempdir().unwrap();
        let server = TestServer::start(|_| Reply::new(410, "Gone"));
        let (bridge, _, sink, helper) =
            connected_with(folder.path(), TakeBrowserAction::Take, |path, _| {
                path.contains("Picked")
            });
        wait_for(|| bridge.is_connected());

        send(
            &helper,
            json!({ "id": "e1", "type": "offer", "offer": offer("o-picked", &server.url("/once.zip"), 128) }),
        );
        let refused = answer(&helper);
        assert_eq!(refused["match"], false);
        send(
            &helper,
            json!({ "type": "decision", "offerId": "o-picked", "cancelled": false, "answered": true, "ms": 20, "holdMs": 3000 }),
        );
        send(
            &helper,
            json!({ "type": "browserFinished", "offerId": "o-picked", "downloadId": 88, "path": r"D:\Picked\once.zip", "bytes": 128 }),
        );
        // Still responsive (`whatever` comes back, no `eraseDownload` was sent ahead of it) and never adopted.
        send(&helper, json!({ "id": "ping", "type": "whatever" }));
        assert_eq!(answer(&helper)["replyTo"], "ping");
        assert!(sink.adopted.lock().unwrap().is_empty());
    }

    #[test]
    fn takes_adopts_torrents_and_handles_magnets() {
        let folder = tempfile::tempdir().unwrap();
        let torrent_bytes = b"d4:infod4:name4:testee".to_vec();
        let body = torrent_bytes.clone();
        let server = TestServer::start(move |request| match request.path.as_str() {
            "/download.php?id=5" => {
                Reply::new(200, body.clone()).with("Content-Type", "application/x-bittorrent")
            }
            "/once.torrent" => Reply::new(410, "Gone"),
            _ => Reply::new(404, "Missing"),
        });
        let (bridge, _, sink, helper) = connected(folder.path(), TakeBrowserAction::Take);
        wait_for(|| bridge.is_connected());

        // 1. Taken .torrent routes to take_browser_torrent (never take_browser_download).
        let mut t_offer = offer("t-take", &server.url("/download.php?id=5"), 22);
        t_offer["name"] = json!("download.php");
        t_offer["kind"] = json!("application/x-bittorrent");
        send(
            &helper,
            json!({ "id": "t1", "type": "offer", "offer": t_offer }),
        );
        let verdict = answer(&helper);
        assert_eq!(verdict["match"], true);
        assert_eq!(verdict["torrent"], true);
        send(
            &helper,
            json!({ "type": "decision", "offerId": "t-take", "cancelled": true, "answered": true, "ms": 20, "holdMs": 3000 }),
        );
        wait_for(|| sink.torrents.lock().unwrap().len() == 1);
        assert!(sink.taken.lock().unwrap().is_empty());
        assert_eq!(sink.torrents.lock().unwrap()[0].2, None);

        // 2. Adopted .torrent (410 refusal) reads finished file, adds to Torrents, sends erase/adopted, and recycles disk file.
        let saved_torrent = folder.path().join("once.torrent");
        fs::write(&saved_torrent, &torrent_bytes).unwrap();
        let mut r_offer = offer("t-refuse", &server.url("/once.torrent"), 22);
        r_offer["name"] = json!("once.torrent");
        r_offer["kind"] = json!("application/x-bittorrent");
        send(
            &helper,
            json!({ "id": "t2", "type": "offer", "offer": r_offer }),
        );
        assert_eq!(answer(&helper)["match"], false);
        send(
            &helper,
            json!({ "type": "decision", "offerId": "t-refuse", "cancelled": false, "answered": true, "ms": 15, "holdMs": 3000 }),
        );
        send(
            &helper,
            json!({ "type": "browserFinished", "offerId": "t-refuse", "downloadId": 99, "path": saved_torrent.display().to_string(), "bytes": 22 }),
        );
        let erase = answer(&helper);
        assert_eq!(erase["type"], "eraseDownload");
        assert_eq!(erase["downloadId"], 99);
        let adopted = answer(&helper);
        assert_eq!(adopted["type"], "adopted");
        assert_eq!(adopted["offerId"], "t-refuse");
        assert_eq!(adopted["duplicate"], false);
        assert_eq!(adopted["torrent"], true);
        wait_for(|| sink.torrents.lock().unwrap().len() == 2 && !saved_torrent.exists());
        assert_eq!(
            sink.torrents.lock().unwrap()[1].2.as_deref(),
            Some(saved_torrent.as_path())
        );
        assert!(sink.adopted.lock().unwrap().is_empty());

        // 3. Magnet click message adds magnet directly and records SeenVerdict::Taken.
        let magnet_url = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Release%20Pack&tr=https://tracker.example/passkey-secret";
        send(
            &helper,
            json!({ "id": "m1", "type": "magnet", "url": magnet_url, "page": "https://site.example/view" }),
        );
        let mag_reply = answer(&helper);
        assert_eq!(mag_reply["handled"], true);
        assert_eq!(
            sink.magnets.lock().unwrap().as_slice(),
            [(magnet_url.to_owned(), false)]
        );
        let seen = bridge.seen();
        assert_eq!(seen[0].name, "Release Pack");
        assert_eq!(seen[0].site, "site.example");
        assert_eq!(seen[0].verdict, SeenVerdict::Taken);
    }

    #[test]
    fn rules_duplicates_send_link_bypassed_and_clear_seen_work() {
        let folder = tempfile::tempdir().unwrap();
        let server = TestServer::start(|_| {
            Reply::new(200, b"zip-body".to_vec()).with("Content-Type", "application/zip")
        });
        let (bridge, heard, sink, helper) = connected(folder.path(), TakeBrowserAction::Leave);
        wait_for(|| bridge.is_connected());

        // 1. set_rules_hold broadcasts hold = true while global take = false.
        bridge.set_rules_hold(true);
        let cfg = answer(&helper);
        assert_eq!(cfg["type"], "config");
        assert_eq!(cfg["take"], false);
        assert_eq!(cfg["hold"], true);

        // 2. Explicit Take rule takes download even though global take is false.
        *sink.rule_decision.lock().unwrap() = Some(TakeBrowserRule {
            take_browser: TakeBrowserAction::Take,
            rule: 2,
            name: Some("Rule Two".to_owned()),
        });
        send(
            &helper,
            json!({ "id": "r1", "type": "offer", "offer": offer("o-rule-take", &server.url("/take.zip"), 8) }),
        );
        let take_verdict = answer(&helper);
        assert_eq!(take_verdict["take"], true);
        assert_eq!(take_verdict["match"], true);
        send(
            &helper,
            json!({ "type": "decision", "offerId": "o-rule-take", "cancelled": true, "answered": true, "ms": 15, "holdMs": 3000 }),
        );
        wait_for(|| sink.taken.lock().unwrap().len() == 1);

        // 3. Explicit Leave rule leaves download even when global take is true.
        bridge.set_take(TakeBrowserAction::Take);
        assert_eq!(answer(&helper)["type"], "config");
        *sink.rule_decision.lock().unwrap() = Some(TakeBrowserRule {
            take_browser: TakeBrowserAction::Leave,
            rule: 3,
            name: Some("Leave Small".to_owned()),
        });
        send(
            &helper,
            json!({ "id": "r2", "type": "offer", "offer": offer("o-rule-leave", &server.url("/small.zip"), 8) }),
        );
        let leave_verdict = answer(&helper);
        assert_eq!(leave_verdict["take"], false);
        assert_eq!(leave_verdict["match"], false);
        assert!(
            leave_verdict["reason"]
                .as_str()
                .unwrap()
                .contains("rule #3")
        );

        // 4. Duplicate match drops stream, calls take_browser_duplicate, notifies duplicate_caught;
        //    skip_duplicate: true bypasses it.
        *sink.rule_decision.lock().unwrap() = None;
        *sink.duplicate_match.lock().unwrap() = Some(PastDownload {
            id: 9,
            preset: String::new(),
            file_path: r"C:\Downloads\file.zip".to_owned(),
            file_size: Some(8),
            format: None,
            downloaded_at: 4242,
            file_exists: false,
            file_count: 1,
        });
        send(
            &helper,
            json!({ "id": "d1", "type": "offer", "offer": offer("o-dup", &server.url("/dup.zip"), 8) }),
        );
        let dup_verdict = answer(&helper);
        assert_eq!(dup_verdict["take"], true);
        assert_eq!(dup_verdict["duplicate"], true);
        send(
            &helper,
            json!({ "type": "decision", "offerId": "o-dup", "cancelled": true, "answered": true, "ms": 20, "holdMs": 3000 }),
        );
        wait_for(|| sink.taken_duplicates.lock().unwrap().len() == 1);
        wait_for(|| heard.duplicates.lock().unwrap().len() == 1);
        assert!(bridge.seen().iter().any(|e| e.id == "o-dup"
            && e.verdict
                == SeenVerdict::Duplicate {
                    downloaded_at: 4242
                }));

        let mut skip_offer = offer("o-skip", &server.url("/dup.zip"), 8);
        skip_offer["skipDuplicate"] = json!(true);
        send(
            &helper,
            json!({ "id": "d2", "type": "offer", "offer": skip_offer }),
        );
        let skip_verdict = answer(&helper);
        assert_eq!(skip_verdict["duplicate"], false);
        send(
            &helper,
            json!({ "type": "decision", "offerId": "o-skip", "cancelled": true, "answered": true, "ms": 20, "holdMs": 3000 }),
        );
        wait_for(|| sink.taken.lock().unwrap().len() == 2);

        // 5. sendLink records SeenVerdict::Sent and forwards normalized storeId; bypassed event records LeftReason::Bypassed.
        send(
            &helper,
            json!({
                "id": "s1",
                "type": "sendLink",
                "url": "https://x.com/i/history/likes",
                "storeId": "firefox-container-6",
                "contents": {
                    "title": "Likes",
                    "found": [
                        { "url": "https://x.com/a.jpg", "element": "image", "text": "", "width": 900, "height": null }
                    ]
                }
            }),
        );
        assert_eq!(answer(&helper)["outcome"], "pending");
        let pages = sink.pages.lock().unwrap().clone();
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].url, "https://x.com/i/history/likes");
        assert_eq!(pages[0].title, "Likes");
        assert_eq!(pages[0].found[0].width, Some(900));
        assert_eq!(pages[0].store_id.as_deref(), Some("firefox-container-6"));
        assert_eq!(
            sink.sent_links.lock().unwrap().as_slice(),
            [(
                "https://x.com/i/history/likes".to_owned(),
                crate::browsers::CookieSource::from_container(Some("firefox-container-6"))
            )]
        );
        send(
            &helper,
            json!({ "type": "event", "name": "bypassed", "data": { "id": "b1", "url": "https://example.com/a.zip", "name": "a.zip" } }),
        );
        wait_for(|| bridge.seen().iter().any(|e| e.id == "b1"));
        assert!(matches!(
            bridge.seen().iter().find(|e| e.id == "b1").unwrap().verdict,
            SeenVerdict::Left {
                reason: LeftReason::Bypassed
            }
        ));

        // The tabs of files whose pages only tell their names to a person.
        send(
            &helper,
            json!({ "type": "event", "name": "filePages", "data": { "pages": [
                { "url": "https://buzzheavier.com/bridge0named", "title": "Just a moment..." },
                { "url": "https://buzzheavier.com/bridge0named", "title": "Pack.zip" },
                { "url": "https://example.com/bridge0named", "title": "Other.zip" },
                { "url": "https://buzzheavier.com/bridge0named" },
            ] } }),
        );
        wait_for(|| !sink.named.lock().unwrap().is_empty());
        let named = sink.named.lock().unwrap();
        assert_eq!(
            named
                .iter()
                .map(|file| (file.id.as_str(), file.name.as_str()))
                .collect::<Vec<_>>(),
            [("bridge0named", "Pack.zip")]
        );
        drop(named);
        // 6. checkUrls returns matching URL statuses from the sink.
        sink.url_statuses.lock().unwrap().insert(
            "https://example.com/done.zip".to_owned(),
            super::super::UrlStatus::Downloaded,
        );
        sink.url_statuses.lock().unwrap().insert(
            "https://example.com/queued.zip".to_owned(),
            super::super::UrlStatus::Queued,
        );
        send(
            &helper,
            json!({
                "id": "c1",
                "type": "checkUrls",
                "urls": [
                    "https://example.com/done.zip",
                    "https://example.com/queued.zip",
                    "https://example.com/other.zip"
                ]
            }),
        );
        let checked = answer(&helper);
        assert_eq!(checked["replyTo"], "c1");
        assert_eq!(
            checked["works"]["https://example.com/done.zip"],
            "example:done"
        );
        assert_eq!(
            checked["marks"]["https://example.com/queued.zip"],
            json!({ "state": "needs-you" })
        );
        assert_eq!(checked["followed"], json!(["someone"]));

        // 7. A badge's menu: what it offers, then what was picked.
        send(
            &helper,
            json!({ "id": "m1", "type": "linkActions", "url": "https://example.com/done.zip" }),
        );
        assert_eq!(
            answer(&helper),
            json!({ "replyTo": "m1", "actions": ["showInFolder", "openInApp"] })
        );
        for (id, action, expected) in [
            ("m2", "openInApp", json!({ "replyTo": "m2", "ok": true })),
            (
                "m3",
                "pause",
                json!({ "replyTo": "m3", "ok": false, "error": "Not running" }),
            ),
        ] {
            send(
                &helper,
                json!({ "id": id, "type": "linkAction", "url": "https://example.com/done.zip", "action": action }),
            );
            assert_eq!(answer(&helper), expected);
        }
        assert_eq!(
            checked["statuses"]["https://example.com/done.zip"],
            "downloaded"
        );
        assert_eq!(
            checked["statuses"]["https://example.com/queued.zip"],
            "queued"
        );
        assert!(
            checked["statuses"]
                .get("https://example.com/other.zip")
                .is_none()
        );

        bridge.clear_seen();
        assert!(bridge.seen().is_empty());
        assert_eq!(heard.cleared.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn asks_each_browser_for_its_own_sign_ins() {
        let folder = tempfile::tempdir().unwrap();
        // As an earlier version left it.
        fs::write(
            folder.path().join(LAST_CONNECTION_FILE),
            r#"{"browser":"Zen","engine":"Firefox 161","extension":"0.6.0","mode":"on","at":5}"#,
        )
        .unwrap();
        let (bridge, _, sink, dia) = connected(folder.path(), TakeBrowserAction::Leave);
        send(&dia, json!({ "type": "helper", "browser": "Dia" }));
        send(
            &dia,
            json!({ "id": "e1", "type": "hello", "extension": "0.7.1", "enabled": true,
                    "browser": { "name": "Chromium", "version": "159" } }),
        );
        assert_eq!(answer(&dia)["signIns"], false);
        wait_for(|| bridge.is_open(CookiesBrowser::Dia));
        assert!(!bridge.is_open(CookiesBrowser::Zen));
        let known: Vec<(Option<String>, bool)> = bridge
            .known_browsers()
            .into_iter()
            .map(|known| (known.last.browser, known.connected))
            .collect();
        assert_eq!(
            known,
            [
                (Some("Dia".to_owned()), true),
                (Some("Zen".to_owned()), false)
            ]
        );
        assert!(bridge.has_extension(CookiesBrowser::Dia));
        assert!(!bridge.has_extension(CookiesBrowser::Edge));

        // A cookie comes whole, for a tool to read.
        let asking = Arc::clone(&bridge);
        let asked =
            thread::spawn(move || asking.cookies(CookiesBrowser::Dia, &["example.com".to_owned()]));
        let question = answer(&dia);
        assert_eq!(question["type"], "getSiteCookies");
        assert_eq!(question["domains"], json!(["example.com"]));
        let cookie = json!({ "domain": ".example.com", "hostOnly": false, "path": "/", "secure": true, "httpOnly": true,
            "expirationDate": 1_900_000_000.5, "name": "sid", "value": "xyz", "sameSite": "lax", "storeId": "0" });
        send(
            &dia,
            json!({ "replyTo": question["id"], "cookies": [cookie], "refused": null }),
        );
        let cookies = asked.join().unwrap();
        assert_eq!(cookies.len(), 1);
        assert_eq!(cookies[0][0].expires, 1_900_000_000);
        assert!(cookies[0][0].include_subdomains && cookies[0][0].secure);
        assert!(!format!("{cookies:?}").contains("xyz"), "never shown");
        assert!(bridge.cookies(CookiesBrowser::Zen, &[]).is_empty());

        // Another browser's download is never asked of it.
        assert_eq!(
            bridge.cookies_for("https://example.com/a.zip", None, Some("Zen")),
            None
        );

        // A link sent from it uses its sign-in when it has one for the site, and only then.
        for (id, name, expected) in [
            ("s1", "sessionid", Some(CookiesBrowser::Dia)),
            ("s2", "csrftoken", None),
        ] {
            send(
                &dia,
                json!({ "id": id, "type": "sendLink", "url": "https://www.instagram.com/p/abc/" }),
            );
            let question = answer(&dia);
            assert_eq!(question["type"], "getSiteCookies");
            assert_eq!(question["domains"], json!(["instagram.com"]));
            send(
                &dia,
                json!({ "replyTo": question["id"], "refused": null,
                    "cookies": [{ "domain": ".instagram.com", "name": name, "value": "xyz" }] }),
            );
            assert_eq!(answer(&dia)["outcome"], "pending");
            let sent = sink.sent_links.lock().unwrap().last().cloned().unwrap();
            assert_eq!(sent.1.and_then(|source| source.browser), expected, "{name}");
        }
    }

    #[test]
    fn lists_the_browsers_on_this_pc_and_which_need_the_new_extension() {
        let known = |browser: &str, engine: &str, extension: &str, connected| KnownBrowser {
            last: BrowserConnection {
                browser: Some(browser.to_owned()),
                engine: Some(engine.to_owned()),
                extension: Some(extension.to_owned()),
                mode: Some("on".to_owned()),
                opener: None,
                at: 0,
            },
            connected,
        };
        let rows = browser_rows(
            &[
                CookiesBrowser::Zen,
                CookiesBrowser::Dia,
                CookiesBrowser::Edge,
            ],
            vec![
                known("Arc", "Chromium 159", "0.6.0", false),
                known("Dia", "Chromium 159", "0.6.0", true),
                known("Zen", "Firefox 161", "0.6.0", false),
            ],
            "0.7.1",
        );
        let seen: Vec<_> = rows
            .iter()
            .map(|row| {
                (
                    row.name.as_str(),
                    row.chromium,
                    row.last.is_some(),
                    row.connected,
                    row.outdated,
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                ("Zen", false, true, false, true),
                // It loads the new one by itself.
                ("Dia", true, true, true, false),
                ("Edge", true, false, false, false),
                ("Arc", true, true, false, false),
            ]
        );
        let current = browser_rows(
            &[],
            vec![known("Zen", "Firefox 161", "0.7.1", true)],
            "0.7.1",
        );
        assert!(!current[0].outdated);
    }

    #[test]
    fn opens_a_browser_with_what_it_said_or_as_windows_finds_it() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("zen.exe");
        fs::write(&program, b"").unwrap();
        let (bridge, _, _, helper) = connected(folder.path(), TakeBrowserAction::Leave);
        send(
            &helper,
            json!({ "type": "helper", "browser": "Zen", "opener": program }),
        );
        send(
            &helper,
            json!({ "id": "e1", "type": "hello", "extension": "0.7.1" }),
        );
        answer(&helper);
        assert_eq!(
            bridge.opener_of("zen").as_deref(),
            program.to_str(),
            "where it is"
        );
        fs::remove_file(&program).unwrap();
        assert_eq!(bridge.opener_of("Zen").as_deref(), Some("zen.exe"));
        assert_eq!(
            bridge.opener_of("Dia").as_deref(),
            Some(r"shell:AppsFolder\TheBrowserCompany.Dia_ttt1ap7aakyb4!Dia")
        );
        assert_eq!(bridge.opener_of("Nothing"), None);
    }

    #[test]
    fn adopt_mode_skips_probe_catches_upfront_duplicates_and_falls_back_for_unknown_size() {
        let folder = tempfile::tempdir().unwrap();
        let probe_hits = Arc::new(AtomicUsize::new(0));
        let hits = Arc::clone(&probe_hits);
        let server = TestServer::start(move |_| {
            hits.fetch_add(1, Ordering::SeqCst);
            Reply::new(200, vec![7u8; 300]).with("Content-Type", "application/zip")
        });
        let (bridge, heard, sink, helper) = connected(folder.path(), TakeBrowserAction::Leave);
        wait_for(|| bridge.is_connected());

        let file = folder.path().join("adopted.zip");
        fs::write(&file, b"zipdata").unwrap();
        *sink.rule_decision.lock().unwrap() = Some(TakeBrowserRule {
            take_browser: TakeBrowserAction::Adopt,
            rule: 2,
            name: Some("Small Browser Downloads".to_owned()),
        });

        // 1. Zero-probe Adopt path with global take = false: server gets ZERO requests.
        send(
            &helper,
            json!({ "id": "a1", "type": "offer", "offer": offer("o-adopt", &server.url("/small.zip"), 300) }),
        );
        let verdict = answer(&helper);
        assert_eq!(verdict["take"], false);
        assert_eq!(verdict["match"], false);
        assert_eq!(verdict["adopt"], true);
        assert_eq!(verdict["ms"], 0);
        assert_eq!(probe_hits.load(Ordering::SeqCst), 0);

        send(
            &helper,
            json!({
                "type": "browserFinished",
                "offerId": "o-adopt",
                "downloadId": 55,
                "path": file.display().to_string(),
                "bytes": 300
            }),
        );
        wait_for(|| sink.adopted.lock().unwrap().len() == 1);
        // Its entry stays in the browser's list: no `eraseDownload` comes first.
        assert_eq!(answer(&helper)["type"], "adopted");
        assert_eq!(
            bridge
                .seen()
                .iter()
                .find(|e| e.id == "o-adopt")
                .unwrap()
                .verdict,
            SeenVerdict::Adopted
        );

        // 2. Upfront local duplicate check on Adopt catches duplicate with zero probe.
        *sink.duplicate_match.lock().unwrap() = Some(PastDownload {
            id: 12,
            preset: String::new(),
            file_path: r"C:\Downloads\old.zip".to_owned(),
            file_size: Some(300),
            format: None,
            downloaded_at: 7777,
            file_exists: true,
            file_count: 1,
        });
        send(
            &helper,
            json!({ "id": "a2", "type": "offer", "offer": offer("o-adopt-dup", &server.url("/dup.zip"), 300) }),
        );
        let dup_verdict = answer(&helper);
        assert_eq!(dup_verdict["take"], true);
        assert_eq!(dup_verdict["match"], true);
        assert_eq!(dup_verdict["duplicate"], true);
        assert_eq!(dup_verdict["ms"], 0);
        assert_eq!(probe_hits.load(Ordering::SeqCst), 0);

        send(
            &helper,
            json!({ "type": "decision", "offerId": "o-adopt-dup", "cancelled": true, "answered": true, "ms": 0, "holdMs": 3000 }),
        );
        wait_for(|| sink.taken_duplicates.lock().unwrap().len() == 1);
        wait_for(|| heard.duplicates.lock().unwrap().len() == 1);

        // 3. skip_duplicate: true on Adopt skips duplicate check + skips probe + adopts once finished.
        let file_skip = folder.path().join("adopted-skip.zip");
        fs::write(&file_skip, b"zipdata").unwrap();
        let mut skip_offer = offer("o-adopt-skip", &server.url("/dup.zip"), 300);
        skip_offer["skipDuplicate"] = json!(true);
        send(
            &helper,
            json!({ "id": "a3", "type": "offer", "offer": skip_offer }),
        );
        let skip_verdict = answer(&helper);
        assert_eq!(skip_verdict["take"], false);
        assert_eq!(skip_verdict["adopt"], true);
        assert_eq!(probe_hits.load(Ordering::SeqCst), 0);

        // 4. depends_on_size + offer.size = None falls back to probe, discovers size < 500, and returns adopt: true.
        *sink.duplicate_match.lock().unwrap() = None;
        *sink.rule_decision.lock().unwrap() = None;
        sink.depends_on_size.store(true, Ordering::SeqCst);
        *sink.rule_decision_for_size.lock().unwrap() = Some((
            500,
            TakeBrowserRule {
                take_browser: TakeBrowserAction::Adopt,
                rule: 2,
                name: Some("Small Browser Downloads".to_owned()),
            },
        ));
        let mut unknown_offer = offer("o-unknown-size", &server.url("/probe-small.zip"), 0);
        unknown_offer["size"] = Value::Null;
        send(
            &helper,
            json!({ "id": "a4", "type": "offer", "offer": unknown_offer }),
        );
        let probed_verdict = answer(&helper);
        assert_eq!(probed_verdict["take"], false);
        assert_eq!(probed_verdict["match"], false);
        assert_eq!(probed_verdict["adopt"], true);
        assert_eq!(probe_hits.load(Ordering::SeqCst), 1);

        let file_unknown = folder.path().join("adopted-unknown.zip");
        fs::write(&file_unknown, b"zipdata").unwrap();
        send(
            &helper,
            json!({
                "type": "browserFinished",
                "offerId": "o-unknown-size",
                "downloadId": 77,
                "path": file_unknown.display().to_string(),
                "bytes": 300
            }),
        );
        wait_for(|| sink.adopted.lock().unwrap().len() == 2);
        assert_eq!(answer(&helper)["type"], "adopted");
    }

    #[test]
    fn adopt_as_the_default_adopts_without_a_probe_and_rules_still_override_it() {
        let folder = tempfile::tempdir().unwrap();
        let probe_hits = Arc::new(AtomicUsize::new(0));
        let hits = Arc::clone(&probe_hits);
        let server = TestServer::start(move |request| {
            hits.fetch_add(1, Ordering::SeqCst);
            match request.path.as_str() {
                "/gone.zip" => Reply::new(410, "Gone"),
                _ => Reply::new(200, vec![7u8; 300]).with("Content-Type", "application/zip"),
            }
        });
        let (bridge, _, sink, helper) = connected(folder.path(), TakeBrowserAction::Adopt);
        wait_for(|| bridge.is_connected());
        assert!(bridge.hold_enabled());

        // 1. No rule: the browser goes on without a probe, and the finished file is adopted.
        send(
            &helper,
            json!({ "id": "d1", "type": "offer", "offer": offer("o-default", &server.url("/a.zip"), 300) }),
        );
        let verdict = answer(&helper);
        assert_eq!(verdict["take"], false);
        assert_eq!(verdict["adopt"], true);
        assert_eq!(probe_hits.load(Ordering::SeqCst), 0);
        let file = folder.path().join("a.zip");
        fs::write(&file, b"zipdata").unwrap();
        send(
            &helper,
            json!({ "type": "browserFinished", "offerId": "o-default", "downloadId": 5,
                    "path": file.display().to_string(), "bytes": 300 }),
        );
        assert_eq!(answer(&helper)["type"], "adopted");
        assert_eq!(sink.adopted.lock().unwrap().len(), 1);

        // 2. A rule that depends on an unknown size is probed for first; matching none, the default still adopts, and
        // a refused probe doesn't claim it would have taken the file.
        sink.depends_on_size.store(true, Ordering::SeqCst);
        for (id, path, adopts) in [("o-sized", "/b.zip", true), ("o-gone", "/gone.zip", false)] {
            let mut unknown = offer(id, &server.url(path), 0);
            unknown["size"] = Value::Null;
            send(
                &helper,
                json!({ "id": id, "type": "offer", "offer": unknown }),
            );
            let verdict = answer(&helper);
            assert_eq!(verdict["take"], false);
            assert_eq!(verdict["adopt"] == json!(true), adopts);
        }
        sink.depends_on_size.store(false, Ordering::SeqCst);

        // 3. A rule's Take and Leave override it.
        for (action, takes) in [
            (TakeBrowserAction::Take, true),
            (TakeBrowserAction::Leave, false),
        ] {
            *sink.rule_decision.lock().unwrap() = Some(TakeBrowserRule {
                take_browser: action,
                rule: 2,
                name: None,
            });
            send(
                &helper,
                json!({ "id": "r", "type": "offer",
                        "offer": offer(&format!("o-{takes}"), &server.url("/c.zip"), 300) }),
            );
            let verdict = answer(&helper);
            assert_eq!(verdict["take"], takes);
            assert_ne!(verdict["adopt"], true);
        }
    }

    #[test]
    fn send_stream_routes_to_sink_and_records_seen_entry() {
        let folder = tempfile::tempdir().unwrap();
        let (_bridge, heard, sink, helper) =
            connected_with(folder.path(), TakeBrowserAction::Leave, |_, _| false);
        *sink.send_outcome.lock().unwrap() = Some(SentLinkOutcome::Pending);
        send(&helper, json!({ "type": "helper", "browser": "Zen" }));

        send(
            &helper,
            json!({
                "id": "s1",
                "type": "sendStream",
                "stream": {
                    "url": "https://cdn.example.com/hls/master.m3u8?token=abc",
                    "kind": "hls",
                    "name": "master.m3u8",
                    "mime": "application/vnd.apple.mpegurl",
                    "size": null,
                    "resolution": "1080p",
                    "pageUrl": "https://vod.example.org/watch/42",
                    "pageTitle": "Example Episode 1",
                    "storeId": "firefox-default",
                    "headers": [{ "name": "Referer", "value": "https://vod.example.org/watch/42" }]
                }
            }),
        );
        let reply = answer(&helper);
        assert_eq!(reply["replyTo"], "s1");
        assert_eq!(reply["outcome"], "pending");

        let sent = sink.sent_streams.lock().unwrap();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].0.resolution.as_deref(), Some("1080p"));
        assert_eq!(sent[0].1.as_deref(), Some("Zen"));

        wait_for(|| !heard.seen.lock().unwrap().is_empty());
        let seen = heard.seen.lock().unwrap();
        assert_eq!(seen[0].name, "Example Episode 1");
        assert_eq!(seen[0].verdict, SeenVerdict::Sent);
    }

    #[test]
    fn send_images_routes_to_sink_and_records_seen_entry() {
        let folder = tempfile::tempdir().unwrap();
        let (_bridge, heard, sink, helper) =
            connected_with(folder.path(), TakeBrowserAction::Leave, |_, _| false);
        send(&helper, json!({ "type": "helper", "browser": "Zen" }));

        send(
            &helper,
            json!({
                "id": "i1",
                "type": "sendImages",
                "batch": {
                    "images": [
                        { "url": "https://cdn.example.com/a.jpg", "name": "a.jpg", "format": "jpg", "width": 1200, "height": 800 },
                        { "url": "https://cdn.example.com/b.png", "name": "b.png", "format": "png", "width": 900, "height": 900 }
                    ],
                    "pageUrl": "https://gallery.example.org/album",
                    "pageTitle": "Spring Photos",
                    "storeId": "firefox-default",
                    "packageName": "Spring Photos",
                    "headers": [{ "name": "Referer", "value": "https://gallery.example.org/album" }]
                }
            }),
        );
        let reply = answer(&helper);
        assert_eq!(reply["replyTo"], "i1");
        assert_eq!(reply["added"], 2);
        assert_eq!(reply["alreadyHere"], 0);
        assert_eq!(reply["packageId"], 7);

        let sent = sink.sent_images.lock().unwrap();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].0.images.len(), 2);
        assert_eq!(sent[0].0.package_name.as_deref(), Some("Spring Photos"));
        assert_eq!(sent[0].1.as_deref(), Some("Zen"));

        wait_for(|| !heard.seen.lock().unwrap().is_empty());
        let seen = heard.seen.lock().unwrap();
        assert_eq!(seen[0].name, "Spring Photos (2 images)");
        assert_eq!(seen[0].verdict, SeenVerdict::Sent);
    }

    #[test]
    fn drops_late_pending_take_when_decided_or_disconnected_and_handles_phase2_flags() {
        let folder = tempfile::tempdir().unwrap();
        let (bridge, heard, _sink, helper) =
            connected_with(folder.path(), TakeBrowserAction::Take, |path, _| {
                path.contains("Picked")
            });
        let server = TestServer::start(|_| {
            Reply::new(200, vec![9u8; 64])
                .with("Content-Type", "application/zip")
                .with("Content-Disposition", "attachment; filename=\"a.zip\"")
        });

        // 1. isPickedFolder RPC respects picked_check.
        send(
            &helper,
            json!({ "id": "pk1", "type": "isPickedFolder", "path": "D:\\Picked\\a.zip" }),
        );
        let picked_reply = answer(&helper);
        assert_eq!(picked_reply["replyTo"], "pk1");
        assert_eq!(picked_reply["picked"], true);

        send(
            &helper,
            json!({ "id": "pk2", "type": "isPickedFolder", "path": "D:\\Downloads\\a.zip" }),
        );
        let default_reply = answer(&helper);
        assert_eq!(default_reply["replyTo"], "pk2");
        assert_eq!(default_reply["picked"], false);

        // 2. pickedFolder: true drops pending take, forgets adoptable, and records Left(PickedFolder).
        let picked_url = server.url("/picked.zip");
        send(
            &helper,
            json!({ "id": "o1", "type": "offer", "offer": offer("o-picked", &picked_url, 64) }),
        );
        let verdict = answer(&helper);
        assert_eq!(verdict["take"], true);
        assert_eq!(
            bridge.take_state.lock().unwrap().pending.len(),
            1,
            "held pending until decision"
        );
        send(
            &helper,
            json!({
                "type": "decision",
                "offerId": "o-picked",
                "cancelled": false,
                "answered": true,
                "pickedFolder": true,
                "ms": 4200,
                "holdMs": 30000
            }),
        );
        wait_for(|| {
            heard.seen.lock().unwrap().iter().any(|entry| {
                entry.id == "o-picked"
                    && matches!(
                        entry.verdict,
                        SeenVerdict::Left {
                            reason: LeftReason::PickedFolder
                        }
                    )
            })
        });
        assert!(bridge.take_state.lock().unwrap().pending.is_empty());
        assert!(bridge.forget_adoptable("o-picked").is_none());

        // 3. userCancelled: true drops pending take, forgets adoptable, and records BrowserOutcome::Cancelled.
        let cancelled_url = server.url("/cancelled.zip");
        send(
            &helper,
            json!({ "id": "o2", "type": "offer", "offer": offer("o-cancel", &cancelled_url, 64) }),
        );
        let _ = answer(&helper);
        send(
            &helper,
            json!({
                "type": "decision",
                "offerId": "o-cancel",
                "cancelled": false,
                "answered": true,
                "userCancelled": true,
                "ms": 4200,
                "holdMs": 30000
            }),
        );
        wait_for(|| {
            heard.seen.lock().unwrap().iter().any(|entry| {
                entry.id == "o-cancel" && entry.browser == Some(BrowserOutcome::Cancelled)
            })
        });
        assert!(bridge.take_state.lock().unwrap().pending.is_empty());
        assert!(bridge.forget_adoptable("o-cancel").is_none());

        // 4. Late insert_pending_take for an already-decided offer drops immediately instead of dangling for 15s.
        send(
            &helper,
            json!({ "type": "decision", "offerId": "o-already-decided", "cancelled": false, "answered": false, "ms": 3000, "holdMs": 3000 }),
        );
        wait_for(|| {
            bridge
                .take_state
                .lock()
                .unwrap()
                .closed_offers
                .iter()
                .any(|id| id == "o-already-decided")
        });
        let client = look::client().unwrap();
        let (_, stream) = look::probe(
            &client,
            &serde_json::from_value::<Offer>(offer("o-already-decided", &picked_url, 64)).unwrap(),
            true,
        );
        bridge.insert_pending_take(PendingTake {
            offer: serde_json::from_value(offer("o-already-decided", &picked_url, 64)).unwrap(),
            browser: None,
            size: 64,
            body: stream.map(ProbeBody::Stream),
            previous: None,
            conn_id: 1,
        });
        assert!(
            !bridge
                .take_state
                .lock()
                .unwrap()
                .pending
                .contains_key("o-already-decided")
        );

        // 5. Late insert_pending_take for a disconnected connection drops immediately.
        let (_, stream2) = look::probe(
            &client,
            &serde_json::from_value::<Offer>(offer("o-closed-conn", &picked_url, 64)).unwrap(),
            true,
        );
        bridge.insert_pending_take(PendingTake {
            offer: serde_json::from_value(offer("o-closed-conn", &picked_url, 64)).unwrap(),
            browser: None,
            size: 64,
            body: stream2.map(ProbeBody::Stream),
            previous: None,
            conn_id: 999_999,
        });
        assert!(
            !bridge
                .take_state
                .lock()
                .unwrap()
                .pending
                .contains_key("o-closed-conn")
        );
    }

    #[test]
    fn resolves_extension_appearance_from_settings_and_system_theme() {
        let mut settings = AppearanceSettings {
            theme: Theme::Auto,
            accent: Accent::Teal,
            custom_accent: "#165e83".to_owned(),
            ..AppearanceSettings::default()
        };
        assert_eq!(
            ExtensionAppearance::from_settings(&settings, Some(ResolvedTheme::Dark)),
            ExtensionAppearance {
                theme: Theme::Auto,
                resolved_theme: Some(ResolvedTheme::Dark),
                accent: Accent::Teal,
                custom_accent: "#165e83".to_owned(),
            }
        );
        assert_eq!(
            serde_json::to_value(ExtensionAppearance::from_settings(&settings, None)).unwrap(),
            json!({ "theme": "auto", "accent": "teal", "customAccent": "#165e83" })
        );

        settings.theme = Theme::Light;
        assert_eq!(
            ExtensionAppearance::from_settings(&settings, Some(ResolvedTheme::Dark)).resolved_theme,
            Some(ResolvedTheme::Light)
        );

        settings.theme = Theme::Dark;
        assert_eq!(
            ExtensionAppearance::from_settings(&settings, Some(ResolvedTheme::Light))
                .resolved_theme,
            Some(ResolvedTheme::Dark)
        );
    }

    #[test]
    fn hello_and_config_sync_appearance_settings() {
        let folder = tempfile::tempdir().unwrap();
        let (bridge, _heard, _sink, helper) =
            connected_with(folder.path(), TakeBrowserAction::Leave, |_, _| false);
        bridge.set_appearance(ExtensionAppearance {
            theme: Theme::Dark,
            resolved_theme: Some(ResolvedTheme::Dark),
            accent: Accent::Rose,
            custom_accent: "#165e83".to_owned(),
        });

        send(
            &helper,
            json!({
                "id": "a1",
                "type": "hello",
                "extension": "0.5.15",
                "enabled": true,
                "browser": { "name": "Firefox", "version": "161.0.1" }
            }),
        );
        let greeting = answer(&helper);
        assert_eq!(
            greeting["appearance"],
            json!({ "theme": "dark", "resolvedTheme": "dark", "accent": "rose", "customAccent": "#165e83" })
        );

        // Unchanged appearance skips redundant broadcast.
        bridge.set_appearance(ExtensionAppearance {
            theme: Theme::Dark,
            resolved_theme: Some(ResolvedTheme::Dark),
            accent: Accent::Rose,
            custom_accent: "#165e83".to_owned(),
        });

        // Updated appearance broadcasts `{ type: "config", ... }` with the new appearance payload.
        bridge.set_appearance(ExtensionAppearance {
            theme: Theme::Light,
            resolved_theme: Some(ResolvedTheme::Light),
            accent: Accent::Custom,
            custom_accent: "#abcdef".to_owned(),
        });
        let config = answer(&helper);
        assert_eq!(config["type"], "config");
        assert_eq!(config["take"], false);
        assert_eq!(config["hold"], false);
        assert_eq!(
            config["appearance"],
            json!({ "theme": "light", "resolvedTheme": "light", "accent": "custom", "customAccent": "#abcdef" })
        );

        // Switching only `resolved_theme` while `theme == Auto` broadcasts a fresh config update.
        bridge.set_appearance(ExtensionAppearance {
            theme: Theme::Auto,
            resolved_theme: Some(ResolvedTheme::Dark),
            accent: Accent::Custom,
            custom_accent: "#abcdef".to_owned(),
        });
        let auto_dark = answer(&helper);
        assert_eq!(
            auto_dark["appearance"],
            json!({ "theme": "auto", "resolvedTheme": "dark", "accent": "custom", "customAccent": "#abcdef" })
        );

        bridge.set_appearance(ExtensionAppearance {
            theme: Theme::Auto,
            resolved_theme: Some(ResolvedTheme::Light),
            accent: Accent::Custom,
            custom_accent: "#abcdef".to_owned(),
        });
        let auto_light = answer(&helper);
        assert_eq!(
            auto_light["appearance"],
            json!({ "theme": "auto", "resolvedTheme": "light", "accent": "custom", "customAccent": "#abcdef" })
        );
    }

    #[test]
    fn handles_downloads_snapshot_subscribe_control_and_progress_broadcasts() {
        let folder = tempfile::tempdir().unwrap();
        let (bridge, _heard, sink, helper) =
            connected_with(folder.path(), TakeBrowserAction::Leave, |_, _| false);

        *sink.downloads_snapshot_state.lock().unwrap() = ExtensionDownloadsSnapshot {
            items: vec![ExtensionDownloadItem {
                id: 42,
                kind: ExtensionDownloadKind::Download,
                title: "Sample Video.mp4".to_owned(),
                site: "example.com".to_owned(),
                state: ExtensionDownloadState::Downloading,
                percent: Some(64.0),
                downloaded_bytes: Some(640),
                total_bytes: Some(1000),
                speed: Some(120),
                error: None,
                added_at: 100,
                can_show_in_folder: false,
            }],
            active_count: 1,
            paused_everything: false,
            overall_percent: Some(64),
            has_failed: false,
        };

        send(&helper, json!({ "id": "d1", "type": "downloadsSnapshot" }));
        let snap = answer(&helper);
        assert_eq!(snap["replyTo"], "d1");
        assert_eq!(snap["snapshot"]["activeCount"], 1);
        assert_eq!(snap["snapshot"]["items"][0]["title"], "Sample Video.mp4");

        send(&helper, json!({ "id": "d2", "type": "subscribeDownloads" }));
        let sub = answer(&helper);
        assert_eq!(sub["replyTo"], "d2");
        assert_eq!(sub["snapshot"]["overallPercent"], 64);

        send(
            &helper,
            json!({
                "id": "d3",
                "type": "controlDownload",
                "control": { "action": "pause", "kind": "download", "id": 42 }
            }),
        );
        let ctrl = answer(&helper);
        // Control broadcasts an updated snapshot too; read past push if it arrived first.
        let ctrl_reply = if ctrl.get("replyTo").is_some() {
            ctrl
        } else {
            answer(&helper)
        };
        assert_eq!(ctrl_reply["replyTo"], "d3");
        assert_eq!(ctrl_reply["ok"], true);
        assert_eq!(sink.download_controls.lock().unwrap()[0].action, "pause");

        send(
            &helper,
            json!({ "id": "d4", "type": "unsubscribeDownloads" }),
        );
        let unsub = answer(&helper);
        let unsub_reply = if unsub.get("replyTo").is_some() {
            unsub
        } else {
            answer(&helper)
        };
        assert_eq!(unsub_reply["replyTo"], "d4");
        assert_eq!(unsub_reply["ok"], true);

        bridge.set_download_progress(ExtensionProgressIndicator {
            active: true,
            percent: Some(55),
            failed: false,
        });
        let progress_msg = answer(&helper);
        assert_eq!(progress_msg["type"], "downloadProgress");
        assert_eq!(progress_msg["progress"]["active"], true);
        assert_eq!(progress_msg["progress"]["percent"], 55);
    }

    #[test]
    fn syncs_custom_notifications_and_routes_extension_toasts() {
        let folder = tempfile::tempdir().unwrap();
        let (bridge, _heard, sink, helper) =
            connected_with(folder.path(), TakeBrowserAction::Leave, |_, _| false);

        send(
            &helper,
            json!({
                "id": "n1",
                "type": "hello",
                "extension": "0.5.13",
                "enabled": true,
                "browser": { "name": "Zen", "version": "1.0" }
            }),
        );
        let greeting = answer(&helper);
        assert_eq!(greeting["customNotifications"], false);

        // Disabled custom notifications returns shown: false and does not call the sink.
        send(
            &helper,
            json!({
                "id": "n2",
                "type": "showToast",
                "toast": { "tone": "success", "title": "Taken by Tsundoku", "body": "file.zip", "target": "queue", "kind": "browserTaken" }
            }),
        );
        let disabled_reply = answer(&helper);
        assert_eq!(disabled_reply["replyTo"], "n2");
        assert_eq!(disabled_reply["shown"], false);
        assert!(sink.extension_toasts.lock().unwrap().is_empty());

        // Enabling broadcasts config update.
        bridge.set_custom_notifications(true);
        let config = answer(&helper);
        assert_eq!(config["type"], "config");
        assert_eq!(config["customNotifications"], true);

        // Empty title is rejected cleanly.
        send(
            &helper,
            json!({
                "id": "n3",
                "type": "showToast",
                "toast": { "tone": "info", "title": "   ", "body": "blank" }
            }),
        );
        let blank_reply = answer(&helper);
        assert_eq!(blank_reply["replyTo"], "n3");
        assert_eq!(blank_reply["shown"], false);
        assert!(sink.extension_toasts.lock().unwrap().is_empty());

        // Valid toast forwards to sink and returns shown: true.
        send(
            &helper,
            json!({
                "id": "n4",
                "type": "showToast",
                "toast": { "tone": "success", "title": "Taken by Tsundoku", "body": "file.zip", "target": "queue", "kind": "browserTaken" }
            }),
        );
        let shown_reply = answer(&helper);
        assert_eq!(shown_reply["replyTo"], "n4");
        assert_eq!(shown_reply["shown"], true);
        let toasts = sink.extension_toasts.lock().unwrap();
        assert_eq!(toasts.len(), 1);
        assert_eq!(toasts[0].title, "Taken by Tsundoku");
        assert_eq!(toasts[0].body, "file.zip");
        assert_eq!(toasts[0].target, NotificationTarget::Queue);
        assert_eq!(toasts[0].kind, Some(NotificationKind::BrowserTaken));
        assert_eq!(toasts[0].tone, NotificationTone::Success);
    }

    #[test]
    fn notify_url_statuses_changed_coalesces_bursts_and_broadcasts_to_all_connected_extensions() {
        let folder = tempfile::tempdir().unwrap();
        let heard = Arc::new(Heard::default());
        let sink = Arc::new(TestSink::default());
        let bridge = Bridge::new_with_url_status_debounce(
            folder.path().to_path_buf(),
            "0.2.232".to_owned(),
            Some("0.5.14".to_owned()),
            TakeBrowserAction::Leave,
            Arc::clone(&heard) as Arc<dyn BridgeListener>,
            Arc::clone(&sink) as Arc<dyn TakeSink>,
            Duration::from_millis(30),
        )
        .unwrap();

        // Calling with zero connected extensions spawns nothing and is a safe no-op.
        bridge.notify_url_statuses_changed();
        assert!(
            !bridge
                .url_status_push
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .scheduled
        );

        let connect_client = |bridge: &Arc<Bridge>| {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let helper = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            let (app_end, _) = listener.accept().unwrap();
            let serving = Arc::clone(bridge);
            thread::spawn(move || serving.serve(Arc::new(app_end)));
            helper
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            send(
                &helper,
                json!({
                    "id": "h",
                    "type": "hello",
                    "extension": "0.5.14",
                    "enabled": true,
                    "browser": { "name": "Firefox", "version": "161.0.1" }
                }),
            );
            let _greeting = answer(&helper);
            helper
        };

        let conn1 = connect_client(&bridge);
        let conn2 = connect_client(&bridge);

        // Five rapid notifications coalesce into a single broadcast with revision 5 to every connected client.
        for _ in 0..5 {
            bridge.notify_url_statuses_changed();
        }
        let push1 = answer(&conn1);
        let push2 = answer(&conn2);
        assert_eq!(
            push1,
            json!({ "type": "urlStatusesChanged", "revision": 5 })
        );
        assert_eq!(
            push2,
            json!({ "type": "urlStatusesChanged", "revision": 5 })
        );

        // Another change after flush delivers a fresh broadcast (revision 6) to every connected client.
        bridge.notify_url_statuses_changed();
        let next1 = answer(&conn1);
        let next2 = answer(&conn2);
        assert_eq!(
            next1,
            json!({ "type": "urlStatusesChanged", "revision": 6 })
        );
        assert_eq!(
            next2,
            json!({ "type": "urlStatusesChanged", "revision": 6 })
        );
    }

    #[test]
    fn adopts_torrent_into_recycle_bin_after_grace_delay_and_retries_locks() {
        let folder = tempfile::tempdir().unwrap();
        let torrent_bytes = b"d4:infod4:name4:testee".to_vec();
        let server = TestServer::start(|_| Reply::new(410, "Gone"));
        let heard = Arc::new(Heard::default());
        let sink = Arc::new(TestSink::default());
        let recycle_bin = Arc::new(FakeRecycleBin::new(2));
        let mut bridge = Bridge::new_with_picked_check(
            folder.path().to_path_buf(),
            "0.3.5".to_owned(),
            Some("0.5.15".to_owned()),
            TakeBrowserAction::Take,
            Arc::clone(&heard) as Arc<dyn BridgeListener>,
            Arc::clone(&sink) as Arc<dyn TakeSink>,
            |_, _| false,
        )
        .unwrap();
        let inner = Arc::get_mut(&mut bridge).expect("unique bridge");
        inner.adopted_torrent_cleanup_delay = Duration::from_millis(120);
        inner.recycle_bin = Arc::clone(&recycle_bin) as Arc<dyn crate::torrents::RecycleBin>;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let helper = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (app_end, _) = listener.accept().unwrap();
        let serving = Arc::clone(&bridge);
        thread::spawn(move || serving.serve(Arc::new(app_end)));
        helper
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        wait_for(|| bridge.is_connected());

        let saved_torrent = folder.path().join("grace.torrent");
        fs::write(&saved_torrent, &torrent_bytes).unwrap();
        let mut r_offer = offer("t-grace", &server.url("/grace.torrent"), 22);
        r_offer["name"] = json!("grace.torrent");
        r_offer["kind"] = json!("application/x-bittorrent");
        send(
            &helper,
            json!({ "id": "tg1", "type": "offer", "offer": r_offer }),
        );
        assert_eq!(answer(&helper)["match"], false);
        send(
            &helper,
            json!({ "type": "decision", "offerId": "t-grace", "cancelled": false, "answered": true, "ms": 10, "holdMs": 3000 }),
        );
        send(
            &helper,
            json!({ "type": "browserFinished", "offerId": "t-grace", "downloadId": 77, "path": saved_torrent.display().to_string(), "bytes": 22 }),
        );

        let erase = answer(&helper);
        assert_eq!(erase["type"], "eraseDownload");
        assert_eq!(erase["downloadId"], 77);
        let adopted = answer(&helper);
        assert_eq!(adopted["type"], "adopted");
        assert_eq!(adopted["torrent"], true);

        // Immediately after adoption completes, the file is still on disk and Recycle Bin hasn't run yet.
        assert_eq!(sink.torrents.lock().unwrap().len(), 1);
        assert_eq!(
            sink.torrents.lock().unwrap()[0].2.as_deref(),
            Some(saved_torrent.as_path())
        );
        assert!(saved_torrent.exists(), "file should wait for grace delay");
        assert!(recycle_bin.recycled.lock().unwrap().is_empty());

        // After grace delay + 2 retryable 0x20 errors, the Recycle Bin succeeds.
        wait_for(|| !recycle_bin.recycled.lock().unwrap().is_empty());
        assert_eq!(recycle_bin.attempts.load(Ordering::SeqCst), 3);
        assert_eq!(
            recycle_bin.recycled.lock().unwrap().as_slice(),
            std::slice::from_ref(&saved_torrent)
        );
        assert!(!saved_torrent.exists());
    }
}
