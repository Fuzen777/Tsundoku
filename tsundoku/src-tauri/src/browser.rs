//! The browser's downloads (Settings → Browser): `tsundoku_core::browser` exposed to the UI. At each start the app
//! registers itself as the browser's helper and listens on its pipe; started by a browser as that helper, the exe only
//! passes messages on (`helper_mode`), before anything of Tauri runs.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use tauri::{AppHandle, Emitter, Manager, State};
use tsundoku_core::browser::{
    Bridge, BridgeListener, BrowserImageBatch, BrowserStatus, BrowserStream, ExtensionAppearance,
    ExtensionDownloadControl, ExtensionDownloadItem, ExtensionDownloadKind, ExtensionDownloadState,
    ExtensionDownloadsSnapshot, ExtensionProgressIndicator, ExtensionToast, FoundLink,
    HelperRegistration, LinkAction, LinkToShow, Offer, PageCheck, ResolvedTheme, SeenDownload,
    SeenRuleContext, SentImagesOutcome, SentLinkOutcome, ShippedExtension, TakeSink, browser_rows,
    extension, find_link, host_name, magnet_display_name, resolve_url_statuses,
};
use tsundoku_core::browsers::{
    BrowserRoots, CookieSource, browser_named, extensions_page, used_browsers,
};
use tsundoku_core::downloads::{
    AdoptedDirect, BrowserCookies, DownloadQueue, QueueState, TakenDirect, video_for_direct,
};
use tsundoku_core::extension_sign_ins::{self, ExtensionSignIns};
use tsundoku_core::history::{History, PastDownload};
use tsundoku_core::hosts::page_names::NamedFile;
use tsundoku_core::metadata::{DirectDetails, VideoInfo};
use tsundoku_core::pending::PendingLinks;
use tsundoku_core::rules::{self, RuleSubject, TakeBrowserRule};
use tsundoku_core::settings::{AppearanceSettings, BrowserSettings, CookiesBrowser, SettingsStore};
use tsundoku_core::toast_stack::NotificationTarget;
use tsundoku_core::torrents::{self, TorrentState, Torrents};
use tsundoku_core::watched::WatchedSources;

/// Sent with a download in Seen in the Browser whenever it changes.
const SEEN_EVENT: &str = "browser-seen";
/// Sent when Seen in the Browser is cleared.
const SEEN_CLEARED_EVENT: &str = "browser-seen-cleared";
/// Sent when a browser connects or leaves, or when Take mode changes.
const STATUS_EVENT: &str = "browser-status-changed";

/// Started by a browser as its helper: passes messages between it and the running app until either side closes, and
/// answers the exit code. `None` for any other launch.
#[cfg(windows)]
pub fn helper_mode(identifier: &str) -> Option<i32> {
    use tsundoku_core::browser::helper;

    let args: Vec<String> = std::env::args().collect();
    if !helper::started_by_browser(&args, &host_name(identifier)) {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    Some(helper::run(
        identifier,
        &helper::AppStart {
            exe: &exe,
            args: crate::background::IN_TRAY_ARG,
            through_explorer: crate::shell::start_through_explorer,
        },
    ))
}

/// The hand-over's state, for the commands.
pub struct Browser {
    bridge: Option<Arc<Bridge>>,
    folder: PathBuf,
    identifier: String,
    helper: HelperRegistration,
    pipe_error: Option<String>,
    extension: Mutex<ShippedExtension>,
    settings: Arc<SettingsStore>,
}

impl Browser {
    /// Updates connected extensions when rules change (e.g. a rule now enables/disables `Take` on browser downloads).
    pub fn rules_changed(&self) {
        if let Some(bridge) = &self.bridge {
            let hold = rules::has_take_browser_rules(&self.settings.get().rules.list);
            bridge.set_rules_hold(hold);
        }
    }

    /// Updates connected extensions when Settings → Appearance or the resolved Windows theme changes.
    pub fn appearance_changed(
        &self,
        appearance: &AppearanceSettings,
        resolved_theme: Option<ResolvedTheme>,
    ) {
        if let Some(bridge) = &self.bridge {
            bridge.set_appearance(ExtensionAppearance::from_settings(
                appearance,
                resolved_theme,
            ));
        }
    }

    /// Updates connected extensions when Settings → General changes Use Custom Stacking Notifications.
    pub fn custom_notifications_changed(&self, enabled: bool) {
        if let Some(bridge) = &self.bridge {
            bridge.set_custom_notifications(enabled);
        }
    }

    /// Updates connected extensions' toolbar icon progress indicator.
    pub fn download_progress_changed(&self, indicator: ExtensionProgressIndicator) {
        if let Some(bridge) = &self.bridge {
            bridge.set_download_progress(indicator);
        }
    }

    /// Signals connected extensions to re-verify tracked page URLs after list mutations.
    pub fn url_statuses_changed(&self) {
        if let Some(bridge) = &self.bridge {
            bridge.notify_url_statuses_changed();
        }
    }

    /// Returns the `SeenDownload` and retained in-memory offer context for **Explain Rule Match**.
    pub fn seen_rule_context(&self, id: &str) -> Option<(SeenDownload, SeenRuleContext)> {
        self.bridge
            .as_ref()
            .and_then(|bridge| bridge.seen_rule_context(id))
    }
}

/// Builds a `VideoInfo` stand-in for a torrent link/name/page (used by `take_browser_rule` and **Explain Rule Match**).
pub fn torrent_stand_in_for_explain(url: String, title: String, page: Option<String>) -> VideoInfo {
    torrent_stand_in(url, title, page)
}

/// Safely notifies connected browser extensions that Pending, Downloads, Torrents, or History changed.
pub fn notify_url_statuses_changed(app: &AppHandle) {
    if let Some(browser) = app.try_state::<Browser>() {
        browser.url_statuses_changed();
    }
}

struct EventListener {
    app: AppHandle,
}

impl BridgeListener for EventListener {
    fn seen(&self, download: &SeenDownload) {
        let _ = self.app.emit(SEEN_EVENT, download);
    }

    fn seen_cleared(&self) {
        let _ = self.app.emit(SEEN_CLEARED_EVENT, ());
    }

    fn duplicate_caught(&self, name: &str, downloaded_at: i64) {
        crate::background::browser_duplicate(&self.app, name, downloaded_at);
    }

    fn connections_changed(&self) {
        let _ = self.app.emit(STATUS_EVENT, ());
    }
}

struct QueueTakeSink {
    queue: Weak<DownloadQueue>,
    pending: Weak<PendingLinks>,
    torrents: Weak<Torrents>,
    history: Weak<History>,
    settings: Arc<SettingsStore>,
    app: AppHandle,
}

/// Shows a work in the main window, asked for by the menu of its badge on a page.
const SHOW_LINK_EVENT: &str = "show-link-from-browser";

impl QueueTakeSink {
    fn found_link(&self, url: &str) -> Option<FoundLink> {
        let history = self.history.upgrade()?;
        let pending = self.pending.upgrade();
        let queue = self.queue.upgrade();
        let torrents = self.torrents.upgrade();
        find_link(
            url,
            &history,
            &pending.map(|pending| pending.list()).unwrap_or_default(),
            &queue.map(|queue| queue.items()).unwrap_or_default(),
            &torrents.map(|torrents| torrents.list()).unwrap_or_default(),
        )
    }

    fn show_link(&self, shown: &LinkToShow) {
        crate::focus_main_window(&self.app);
        let _ = self.app.emit_to("main", SHOW_LINK_EVENT, shown);
    }
}

fn torrent_stand_in(url: String, title: String, page: Option<String>) -> VideoInfo {
    VideoInfo {
        site: torrents::SITE.to_owned(),
        site_name: torrents::SITE_NAME.to_owned(),
        video_id: String::new(),
        url,
        title,
        uploader: None,
        account: None,
        duration_seconds: None,
        upload_date: None,
        thumbnail_url: None,
        best_height: None,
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
        direct: Some(DirectDetails {
            from_browser: true,
            page,
            size_unknown: true,
            store_id: None,
            ..DirectDetails::default()
        }),
        checksum: None,
    }
}

impl TakeSink for QueueTakeSink {
    fn name_file(&self, named: &NamedFile) {
        if let Some(pending) = self.pending.upgrade() {
            pending.name_file(named);
        }
        if let Some(queue) = self.queue.upgrade() {
            queue.name_file(named);
        }
    }

    fn take_browser_download(&self, taken: TakenDirect) -> Result<i64, String> {
        let queue = self
            .queue
            .upgrade()
            .ok_or_else(|| "the download queue is closed".to_owned())?;
        match self.pending.upgrade() {
            Some(pending) => pending.take_browser_download(taken),
            None => queue.take_direct(taken),
        }
        .map_err(|error| error.to_string())
    }

    fn take_browser_duplicate(
        &self,
        taken: TakenDirect,
        _previous: PastDownload,
    ) -> Result<i64, String> {
        let pending = self
            .pending
            .upgrade()
            .ok_or_else(|| "the pending links are closed".to_owned())?;
        pending
            .add_browser_duplicate(taken)
            .map_err(|error| error.to_string())
    }

    fn find_browser_duplicate(&self, offer: &Offer, size: Option<u64>) -> Option<PastDownload> {
        let history = self.history.upgrade()?;
        let page_or_url = offer
            .page
            .as_deref()
            .or(offer.first_url.as_deref())
            .unwrap_or(&offer.url);
        let safe_name = video_for_direct(offer, size).title;
        history
            .find_browser_duplicate(page_or_url, &safe_name, size)
            .ok()
            .flatten()
    }

    fn adopt_browser_download(&self, adopted: AdoptedDirect) -> Result<bool, String> {
        let queue = self
            .queue
            .upgrade()
            .ok_or_else(|| "the download queue is closed".to_owned())?;
        match self.pending.upgrade() {
            Some(pending) => pending.adopt_browser_download(adopted),
            None => queue.adopt_direct(adopted),
        }
        .map_err(|error| error.to_string())
    }

    fn is_valid_torrent(&self, bytes: &[u8]) -> bool {
        self.torrents
            .upgrade()
            .is_some_and(|torrents| torrents.is_valid_torrent_file(bytes))
    }

    fn take_browser_torrent(
        &self,
        name: &str,
        bytes: &[u8],
        source_path: Option<&Path>,
        skip_duplicate: bool,
    ) -> Result<bool, String> {
        let torrents = self
            .torrents
            .upgrade()
            .ok_or_else(|| "the torrent list is closed".to_owned())?;
        let outcome = match source_path {
            Some(path) => torrents.add_adopted_browser_file(name, bytes, path, skip_duplicate),
            None => torrents
                .add_browser_file(name, bytes, skip_duplicate)
                .map(|added| tsundoku_core::torrents::AdoptedBrowserTorrent {
                    added,
                    suppress_already_here: false,
                }),
        };
        outcome
            .map(|result| {
                if result.added.added == 0
                    && result.added.already_here > 0
                    && !result.suppress_already_here
                {
                    crate::background::browser_torrent_already_here(&self.app, name);
                }
                result.added.added > 0 || result.added.already_here > 0
            })
            .map_err(|error| error.to_string())
    }

    fn take_browser_magnet(&self, link: &str, skip_duplicate: bool) -> Result<bool, String> {
        let torrents = self
            .torrents
            .upgrade()
            .ok_or_else(|| "the torrent list is closed".to_owned())?;
        torrents
            .add_browser_magnet(link, skip_duplicate)
            .map(|added| {
                if added.added == 0 && added.already_here > 0 {
                    crate::background::browser_torrent_already_here(
                        &self.app,
                        &magnet_display_name(link),
                    );
                }
                added.added > 0 || added.already_here > 0
            })
            .map_err(|error| error.to_string())
    }

    fn take_browser_rule(
        &self,
        offer: &Offer,
        size: Option<u64>,
        is_torrent: bool,
    ) -> Option<TakeBrowserRule> {
        let settings = self.settings.get();
        let file_types = &settings.file_types.0;
        let rules = &settings.rules.list;
        let direct_video = video_for_direct(offer, size.or(offer.size));
        let video = if is_torrent {
            torrent_stand_in(direct_video.url, direct_video.title, offer.page.clone())
        } else {
            direct_video
        };
        let mut extra_links = vec![offer.url.as_str()];
        if let Some(first) = offer.first_url.as_deref() {
            extra_links.push(first);
        }
        let subject = RuleSubject {
            video: &video,
            preset: None,
            file_types,
            known_size: None,
        };
        if !is_torrent
            && rules::leaves_to_browser(&settings.rules.leave_browser, &subject, &extra_links)
        {
            return Some(TakeBrowserRule {
                take_browser: tsundoku_core::rules::TakeBrowserAction::Leave,
                rule: 0,
                name: Some("Leave to Browser".to_owned()),
            });
        }
        rules::take_browser_rule_with_links(rules, &subject, &extra_links)
    }

    fn take_browser_depends_on_size(&self) -> bool {
        let settings = self.settings.get();
        rules::take_browser_depends_on_size_with_skip(
            &settings.rules.list,
            &settings.rules.leave_browser,
        )
    }

    fn take_browser_rule_for_magnet(
        &self,
        link: &str,
        page: Option<&str>,
    ) -> Option<TakeBrowserRule> {
        let settings = self.settings.get();
        let file_types = &settings.file_types.0;
        let rules = &settings.rules.list;
        let video = torrent_stand_in(
            link.to_owned(),
            "Magnet Link".to_owned(),
            page.map(str::to_owned),
        );
        let subject = RuleSubject {
            video: &video,
            preset: None,
            file_types,
            known_size: None,
        };
        rules::take_browser_rule_with_links(rules, &subject, &[])
    }

    fn send_browser_link(
        &self,
        url: &str,
        cookie_source: Option<&tsundoku_core::browsers::CookieSource>,
    ) -> SentLinkOutcome {
        crate::background::send_from_extension(&self.app, url, cookie_source)
    }

    fn keep_browser_page(&self, page: tsundoku_core::page_files::SentPage) {
        if let Some(finder) = self
            .app
            .try_state::<Arc<tsundoku_core::page_files::PageFinder>>()
        {
            finder.keep(page);
        }
    }

    fn send_browser_stream(
        &self,
        stream: BrowserStream,
        browser: Option<String>,
    ) -> SentLinkOutcome {
        crate::background::send_stream_from_extension(&self.app, stream, browser)
    }

    fn send_browser_images(
        &self,
        batch: BrowserImageBatch,
        browser: Option<String>,
    ) -> SentImagesOutcome {
        crate::background::send_images_from_extension(&self.app, batch, browser)
    }

    fn check_urls(&self, urls: &[String]) -> PageCheck {
        let Some(history) = self.history.upgrade() else {
            return PageCheck::default();
        };
        let pending = self.pending.upgrade();
        let queue = self.queue.upgrade();
        let torrents = self.torrents.upgrade();
        // Opened after the bridge.
        let followed = self
            .app
            .try_state::<Arc<WatchedSources>>()
            .map(|watched| watched.followed_creators())
            .unwrap_or_default();
        resolve_url_statuses(
            urls,
            &history,
            pending.as_deref(),
            queue.as_deref(),
            torrents.as_deref(),
            &followed,
        )
    }

    fn link_actions(&self, url: &str) -> Vec<LinkAction> {
        self.found_link(url)
            .map(|found| found.actions())
            .unwrap_or_default()
    }

    fn run_link_action(&self, url: &str, action: LinkAction) -> Result<(), String> {
        let gone = || "It isn't in Tsundoku any more.".to_owned();
        let found = self.found_link(url).ok_or_else(gone)?;
        match action {
            LinkAction::ShowInFolder => {
                let (download, ..) = found.downloaded.ok_or_else(gone)?;
                let history = self.history.upgrade().ok_or_else(gone)?;
                let path = history
                    .download_path(download.id)
                    .map_err(|error| error.to_string())?;
                crate::shell::show_in_folders(&[path]).map_err(|error| error.to_string())
            }
            LinkAction::OpenInApp => {
                self.show_link(&found.shown());
                Ok(())
            }
            LinkAction::DownloadAgain => {
                self.show_link(&found.again().ok_or_else(gone)?);
                Ok(())
            }
            LinkAction::Pause | LinkAction::Resume | LinkAction::Retry => {
                let controlled = found
                    .controlled
                    .filter(|controlled| controlled.action == action)
                    .ok_or_else(|| "It changed meanwhile. Open the menu again.".to_owned())?;
                let name = match action {
                    LinkAction::Pause => "pause",
                    LinkAction::Resume => "resume",
                    _ => "retry",
                };
                self.control_download(ExtensionDownloadControl {
                    action: name.to_owned(),
                    kind: controlled.is_torrent.then(|| "torrent".to_owned()),
                    id: Some(controlled.id),
                })
            }
        }
    }

    fn downloads_snapshot(&self) -> ExtensionDownloadsSnapshot {
        let mut items: Vec<ExtensionDownloadItem> = Vec::new();
        let mut finished_downloads: Vec<ExtensionDownloadItem> = Vec::new();

        if let Some(queue) = self.queue.upgrade() {
            for item in queue.items() {
                let state = match item.state {
                    QueueState::Running => ExtensionDownloadState::Downloading,
                    QueueState::Waiting => ExtensionDownloadState::Waiting,
                    QueueState::Stopped => ExtensionDownloadState::Paused,
                    QueueState::Done => ExtensionDownloadState::Finished,
                    QueueState::Failed => ExtensionDownloadState::Failed,
                };
                let (percent, downloaded_bytes, total_bytes, speed) = match &item.progress {
                    Some(progress) => {
                        let pct = progress.fraction.map(|f| (f * 100.0).clamp(0.0, 100.0));
                        let spd = if state == ExtensionDownloadState::Downloading {
                            progress
                                .speed
                                .filter(|s| s.is_finite() && *s > 0.0)
                                .map(|s| s.round() as u64)
                        } else {
                            None
                        };
                        (pct, progress.downloaded_bytes, progress.total_bytes, spd)
                    }
                    None if state == ExtensionDownloadState::Finished => {
                        let size = item
                            .result
                            .as_ref()
                            .and_then(|r| r.file_size)
                            .and_then(|s| u64::try_from(s).ok());
                        (Some(100.0), size, size, None)
                    }
                    None => (None, None, None, None),
                };
                let mapped = ExtensionDownloadItem {
                    id: item.id,
                    kind: ExtensionDownloadKind::Download,
                    title: item.custom_name.clone().unwrap_or(item.video.title),
                    site: if item.video.site_name.trim().is_empty() {
                        item.video.site
                    } else {
                        item.video.site_name
                    },
                    state,
                    percent,
                    downloaded_bytes,
                    total_bytes,
                    speed,
                    error: item.error.as_ref().map(ToString::to_string),
                    added_at: item.added_at,
                    can_show_in_folder: state == ExtensionDownloadState::Finished
                        && item.result.is_some(),
                };
                if state == ExtensionDownloadState::Finished {
                    finished_downloads.push(mapped);
                } else {
                    items.push(mapped);
                }
            }
        }
        finished_downloads.sort_by_key(|item| std::cmp::Reverse(item.added_at));
        finished_downloads.truncate(40);
        items.extend(finished_downloads);

        if let Some(torrents) = self.torrents.upgrade() {
            for torrent in torrents.list() {
                if torrent.state == TorrentState::Ready {
                    continue;
                }
                let state = match torrent.state {
                    TorrentState::GettingFileList
                    | TorrentState::Waiting
                    | TorrentState::Moving => ExtensionDownloadState::Waiting,
                    TorrentState::Checking | TorrentState::Downloading => {
                        ExtensionDownloadState::Downloading
                    }
                    TorrentState::Stopped => ExtensionDownloadState::Paused,
                    TorrentState::Seeding => ExtensionDownloadState::Seeding,
                    TorrentState::Finished => ExtensionDownloadState::Finished,
                    TorrentState::FilesMissing | TorrentState::NeedsAttention => {
                        ExtensionDownloadState::Failed
                    }
                    TorrentState::Ready => continue,
                };
                let (percent, downloaded_bytes, total_bytes, speed) = match &torrent.progress {
                    Some(progress) => {
                        let pct = if torrent.state == TorrentState::Checking {
                            progress
                                .checked
                                .map(|c| (f64::from(c) * 100.0).clamp(0.0, 100.0))
                        } else if progress.wanted > 0 {
                            Some(
                                (progress.done as f64 / progress.wanted as f64 * 100.0)
                                    .clamp(0.0, 100.0),
                            )
                        } else {
                            None
                        };
                        let spd = if state == ExtensionDownloadState::Downloading
                            && progress.download_speed > 0
                        {
                            Some(progress.download_speed)
                        } else {
                            None
                        };
                        (
                            pct,
                            Some(progress.done),
                            (progress.wanted > 0).then_some(progress.wanted),
                            spd,
                        )
                    }
                    None if matches!(
                        state,
                        ExtensionDownloadState::Finished | ExtensionDownloadState::Seeding
                    ) =>
                    {
                        (Some(100.0), None, None, None)
                    }
                    None => (None, None, None, None),
                };
                let title = torrent
                    .custom_name
                    .clone()
                    .or(torrent.name)
                    .unwrap_or_else(|| "Torrent".to_owned());
                let site = torrent
                    .trackers
                    .first()
                    .map(|tracker| tracker.name.clone())
                    .unwrap_or_else(|| torrents::SITE_NAME.to_owned());
                items.push(ExtensionDownloadItem {
                    id: torrent.id,
                    kind: ExtensionDownloadKind::Torrent,
                    title,
                    site,
                    state,
                    percent,
                    downloaded_bytes,
                    total_bytes,
                    speed,
                    error: torrent.problem.as_ref().map(ToString::to_string),
                    added_at: torrent.added_at,
                    can_show_in_folder: matches!(
                        state,
                        ExtensionDownloadState::Finished | ExtensionDownloadState::Seeding
                    ),
                });
            }
        }

        let bucket = |state: ExtensionDownloadState| match state {
            ExtensionDownloadState::Downloading => 0u8,
            ExtensionDownloadState::Waiting => 1,
            ExtensionDownloadState::Paused => 2,
            ExtensionDownloadState::Failed => 3,
            ExtensionDownloadState::Seeding => 4,
            ExtensionDownloadState::Finished => 5,
        };
        items.sort_by(|a, b| {
            bucket(a.state)
                .cmp(&bucket(b.state))
                .then_with(|| b.added_at.cmp(&a.added_at))
        });

        let active_count = u32::try_from(
            items
                .iter()
                .filter(|item| {
                    matches!(
                        item.state,
                        ExtensionDownloadState::Downloading
                            | ExtensionDownloadState::Waiting
                            | ExtensionDownloadState::Paused
                    )
                })
                .count(),
        )
        .unwrap_or(u32::MAX);
        let has_failed = items
            .iter()
            .any(|item| item.state == ExtensionDownloadState::Failed);
        let downloading_percents: Vec<f64> = items
            .iter()
            .filter(|item| item.state == ExtensionDownloadState::Downloading)
            .filter_map(|item| item.percent)
            .collect();
        let overall_percent = if downloading_percents.is_empty() {
            None
        } else {
            let avg = downloading_percents.iter().sum::<f64>() / downloading_percents.len() as f64;
            Some(avg.round().clamp(0.0, 100.0) as u8)
        };
        let paused_everything = self.settings.get().paused.any();

        ExtensionDownloadsSnapshot {
            items,
            active_count,
            paused_everything,
            overall_percent,
            has_failed,
        }
    }

    fn control_download(&self, control: ExtensionDownloadControl) -> Result<(), String> {
        let is_torrent = control.kind.as_deref() == Some("torrent");
        match control.action.as_str() {
            "togglePauseAll" => crate::pause::toggle(&self.app)
                .map(|_| ())
                .map_err(|e| e.to_string()),
            "openInApp" => {
                let target = if is_torrent {
                    NotificationTarget::Torrents
                } else {
                    NotificationTarget::Queue
                };
                crate::focus_main_window(&self.app);
                let _ = self.app.emit_to("main", "navigate-to-view", target);
                Ok(())
            }
            "pause" => {
                let id = control.id.ok_or_else(|| "missing id".to_owned())?;
                if is_torrent {
                    let torrents = self
                        .torrents
                        .upgrade()
                        .ok_or_else(|| "the torrent list is closed".to_owned())?;
                    let is_seeding = torrents
                        .list()
                        .into_iter()
                        .find(|t| t.id == id)
                        .is_some_and(|t| t.state == TorrentState::Seeding);
                    if is_seeding {
                        torrents.stop_seeding(id).map_err(|e| e.to_string())
                    } else {
                        torrents.stop(id).map_err(|e| e.to_string())
                    }
                } else {
                    let queue = self
                        .queue
                        .upgrade()
                        .ok_or_else(|| "the download queue is closed".to_owned())?;
                    queue.stop(id).map_err(|e| e.to_string())
                }
            }
            "resume" => {
                let id = control.id.ok_or_else(|| "missing id".to_owned())?;
                if is_torrent {
                    let torrents = self
                        .torrents
                        .upgrade()
                        .ok_or_else(|| "the torrent list is closed".to_owned())?;
                    let is_finished = torrents
                        .list()
                        .into_iter()
                        .find(|t| t.id == id)
                        .is_some_and(|t| t.state == TorrentState::Finished);
                    if is_finished {
                        torrents.resume_seeding(id).map_err(|e| e.to_string())
                    } else {
                        torrents.resume(id).map_err(|e| e.to_string())
                    }
                } else {
                    let queue = self
                        .queue
                        .upgrade()
                        .ok_or_else(|| "the download queue is closed".to_owned())?;
                    queue.resume(id).map_err(|e| e.to_string())
                }
            }
            "retry" => {
                let id = control.id.ok_or_else(|| "missing id".to_owned())?;
                if is_torrent {
                    let torrents = self
                        .torrents
                        .upgrade()
                        .ok_or_else(|| "the torrent list is closed".to_owned())?;
                    torrents.try_again(id).map_err(|e| e.to_string())
                } else {
                    let queue = self
                        .queue
                        .upgrade()
                        .ok_or_else(|| "the download queue is closed".to_owned())?;
                    queue.retry(id).map_err(|e| e.to_string())
                }
            }
            "cancel" => {
                let id = control.id.ok_or_else(|| "missing id".to_owned())?;
                if is_torrent {
                    let torrents = self
                        .torrents
                        .upgrade()
                        .ok_or_else(|| "the torrent list is closed".to_owned())?;
                    torrents
                        .remove(&[id], false)
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                } else {
                    let queue = self
                        .queue
                        .upgrade()
                        .ok_or_else(|| "the download queue is closed".to_owned())?;
                    queue.cancel(id).map_err(|e| e.to_string())
                }
            }
            "showInFolder" => {
                let id = control.id.ok_or_else(|| "missing id".to_owned())?;
                let path = if is_torrent {
                    let torrents = self
                        .torrents
                        .upgrade()
                        .ok_or_else(|| "the torrent list is closed".to_owned())?;
                    torrents.primary_file_path(id).map_err(|e| e.to_string())?
                } else {
                    let queue = self
                        .queue
                        .upgrade()
                        .ok_or_else(|| "the download queue is closed".to_owned())?;
                    let item = queue
                        .items()
                        .into_iter()
                        .find(|entry| entry.id == id)
                        .ok_or_else(|| "download not found".to_owned())?;
                    let raw = item.result.map(|r| r.file_path).unwrap_or(item.folder);
                    PathBuf::from(raw)
                };
                crate::shell::show_in_folders(&[path]).map_err(|e| e.to_string())
            }
            other => Err(format!("unknown action: {other}")),
        }
    }

    fn show_extension_toast(&self, toast: ExtensionToast) -> bool {
        crate::background::show_extension_toast(&self.app, toast)
    }

    fn browser_connected(&self, browser: Option<&str>) {
        if let Some(queue) = self.queue.upgrade() {
            queue.browser_connected(browser);
        }
        if let Some(pending) = self.pending.upgrade() {
            pending.browser_connected(browser);
        }
        // Opened after the bridge.
        if let Some(watched) = self.app.try_state::<Arc<WatchedSources>>() {
            watched.browser_connected(browser);
        }
    }

    fn uses_sign_ins_of(&self, browser: CookiesBrowser) -> bool {
        let settings = self.settings.get();
        let is_it =
            |source: Option<&CookieSource>| source.and_then(|own| own.browser) == Some(browser);
        settings.downloads.cookies_browser == Some(browser)
            || settings
                .downloads
                .site_cookie_sources
                .values()
                .any(|source| is_it(Some(source)))
            || settings
                .rules
                .list
                .iter()
                .any(|rule| rule.enabled && is_it(rule.cookies_from.as_ref()))
            || self
                .app
                .try_state::<Arc<WatchedSources>>()
                .is_some_and(|watched| watched.uses_sign_ins_of(browser))
            || self
                .queue
                .upgrade()
                .is_some_and(|queue| queue.waits_for_browser())
    }
}

/// Registers this exe as the browser's helper and listens for it, connecting the bridge to `queue`, `torrents`, and
/// `history` for Take/Adopt, rule decisions, duplicate checks, and live cookie queries. A failure leaves the
/// browser's downloads as they are and is shown in Settings → Browser.
pub fn start(
    app: &AppHandle,
    folder: PathBuf,
    settings: Arc<SettingsStore>,
    queue: Arc<DownloadQueue>,
    pending: Arc<PendingLinks>,
    torrents: Arc<Torrents>,
    history: Arc<History>,
) {
    let identifier = app.config().identifier.clone();
    let helper = register(&folder, &identifier);
    // The extension to install, packed for this copy's helper.
    let extension = pack_extension(&folder, &identifier);
    let take = settings.get().browser.take;
    let hold_rules = rules::has_take_browser_rules(&settings.get().rules.list);
    let bridge = Bridge::new(
        folder.clone(),
        app.package_info().version.to_string(),
        Some(extension.version.clone()),
        take,
        Arc::new(EventListener { app: app.clone() }),
        Arc::new(QueueTakeSink {
            queue: Arc::downgrade(&queue),
            pending: Arc::downgrade(&pending),
            torrents: Arc::downgrade(&torrents),
            history: Arc::downgrade(&history),
            settings: Arc::clone(&settings),
            app: app.clone(),
        }),
    )
    .ok();
    if let Some(bridge) = &bridge {
        bridge.set_rules_hold(hold_rules);
        bridge.set_custom_notifications(settings.get().adding.custom_notifications);
        let saved_appearance = settings.get().appearance;
        bridge.set_appearance(ExtensionAppearance::from_settings(
            &saved_appearance,
            crate::appearance::resolve_theme(app, saved_appearance.theme),
        ));
        let cloned = Arc::clone(bridge);
        let cookies: Arc<dyn BrowserCookies> = cloned;
        queue.set_browser_cookies(Arc::downgrade(&cookies));
        let sign_ins: Arc<dyn ExtensionSignIns> = Arc::<Bridge>::clone(bridge);
        extension_sign_ins::ask_through(Arc::downgrade(&sign_ins));
    }
    let pipe_error = match &bridge {
        Some(bridge) => listen(bridge, &identifier).err(),
        None => Some("Tsundoku's web client couldn't start".to_owned()),
    };
    app.manage(Browser {
        bridge,
        folder,
        identifier,
        helper,
        pipe_error,
        extension: Mutex::new(extension),
        settings,
    });
}

fn pack_extension(folder: &std::path::Path, identifier: &str) -> ShippedExtension {
    let host = host_name(identifier);
    let packed = extension::write(folder, &host);
    let unpacked = extension::write_unpacked(folder, &host);
    let path = |written: &std::io::Result<PathBuf>| {
        written
            .as_ref()
            .ok()
            .map(|written| written.display().to_string())
    };
    ShippedExtension {
        version: extension::version(),
        file: path(&packed),
        folder: path(&unpacked),
        error: packed
            .err()
            .or(unpacked.err())
            .map(|error| error.to_string()),
    }
}

#[cfg(windows)]
fn live_registration(
    folder: &std::path::Path,
    identifier: &str,
    fallback: &HelperRegistration,
) -> HelperRegistration {
    use fuzen_launch::WindowsRegistry;

    let Ok(exe) = std::env::current_exe() else {
        return fallback.clone();
    };
    tsundoku_core::browser::inspect(&WindowsRegistry, folder, identifier, &exe)
}

#[cfg(not(windows))]
fn live_registration(
    _folder: &std::path::Path,
    _identifier: &str,
    _fallback: &HelperRegistration,
) -> HelperRegistration {
    HelperRegistration::Unsupported
}

#[cfg(windows)]
fn register(folder: &std::path::Path, identifier: &str) -> HelperRegistration {
    use fuzen_launch::WindowsRegistry;

    let registered = std::env::current_exe().and_then(|exe| {
        tsundoku_core::browser::register(&WindowsRegistry, folder, identifier, &exe)
    });
    match registered {
        Ok(_) => HelperRegistration::Registered,
        Err(error) => HelperRegistration::Failed {
            error: error.to_string(),
        },
    }
}

#[cfg(not(windows))]
fn register(_folder: &std::path::Path, _identifier: &str) -> HelperRegistration {
    HelperRegistration::Unsupported
}

#[cfg(windows)]
fn listen(bridge: &Arc<Bridge>, identifier: &str) -> Result<(), String> {
    bridge
        .listen(&tsundoku_core::browser::pipe_name(identifier))
        .map_err(|error| error.to_string())
}

#[cfg(not(windows))]
fn listen(_bridge: &Arc<Bridge>, _identifier: &str) -> Result<(), String> {
    Ok(())
}

fn status_of(
    browser: &Browser,
    helper: HelperRegistration,
    extension: ShippedExtension,
) -> BrowserStatus {
    let used = BrowserRoots::of_this_user()
        .map(|roots| used_browsers(&roots))
        .unwrap_or_default();
    let known = browser
        .bridge
        .as_ref()
        .map(|bridge| bridge.known_browsers())
        .unwrap_or_default();
    BrowserStatus {
        helper,
        pipe_error: browser.pipe_error.clone(),
        take: browser.settings.get().browser.take,
        browsers: browser_rows(&used, known, &extension.version),
        extension,
    }
}

/// Where the hand-over stands (inspecting native messaging registration live).
#[tauri::command]
pub fn browser_status(browser: State<'_, Browser>) -> BrowserStatus {
    let helper = live_registration(&browser.folder, &browser.identifier, &browser.helper);
    let extension = browser
        .extension
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    status_of(&browser, helper, extension)
}

/// Re-registers the native messaging host for this copy and re-packs the extension, returning updated status.
#[tauri::command]
pub fn repair_browser_connection(app: AppHandle, browser: State<'_, Browser>) -> BrowserStatus {
    let reg = register(&browser.folder, &browser.identifier);
    let extension = pack_extension(&browser.folder, &browser.identifier);
    *browser
        .extension
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = extension.clone();
    let _ = app.emit(STATUS_EVENT, ());
    let helper = if matches!(reg, HelperRegistration::Registered) {
        live_registration(&browser.folder, &browser.identifier, &reg)
    } else {
        reg
    };
    status_of(&browser, helper, extension)
}

/// Clears the in-memory list of downloads seen from the browser.
#[tauri::command]
pub fn clear_browser_seen(browser: State<'_, Browser>) {
    if let Some(bridge) = &browser.bridge {
        bridge.clear_seen();
    }
}

/// Saves Settings → Browser and pushes Look/Take mode to any connected extension.
#[tauri::command]
pub fn set_browser_options(
    browser: State<'_, Browser>,
    options: BrowserSettings,
) -> Result<BrowserSettings, String> {
    browser
        .settings
        .update(|settings| settings.browser = options)
        .map_err(|error| error.to_string())?;
    if let Some(bridge) = &browser.bridge {
        bridge.set_take(options.take);
    }
    Ok(options)
}

/// Shows the packed extension in its folder, for installing it in a Firefox-based browser, or the folder a
/// Chromium-based one loads (`unpacked`).
#[tauri::command]
pub async fn show_browser_extension(
    browser: State<'_, Browser>,
    unpacked: bool,
) -> Result<(), String> {
    let extension = browser
        .extension
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let shown = if unpacked {
        extension.folder
    } else {
        extension.file
    };
    let Some(file) = shown.map(PathBuf::from) else {
        return Err(extension.error.unwrap_or_default());
    };
    crate::shell::in_background(
        move || crate::shell::show_in_folders(&[file]).map_err(|error| error.to_string()),
        |error| error,
    )
    .await
}

/// Opens a browser by its name: one something waits for (`Hold::BrowserClosed`, `PreviewError::BrowserClosed`), or one
/// the extension is being installed in, on its page for that when it goes there by itself (`ExtensionsPage::opens`).
#[tauri::command]
pub async fn open_browser(
    browser: State<'_, Browser>,
    name: String,
    on_extensions_page: bool,
) -> Result<(), String> {
    let page = browser_named(&name)
        .filter(|_| on_extensions_page)
        .map(extensions_page)
        .filter(|page| page.opens);
    let opener = browser
        .bridge
        .as_ref()
        .and_then(|bridge| bridge.opener_of(&name))
        .ok_or_else(|| format!("Tsundoku doesn't know where {name} is."))?;
    crate::shell::in_background(
        move || {
            crate::shell::open_app(&opener, page.map(|page| page.address))
                .map_err(|error| error.to_string())
        },
        |error| error,
    )
    .await
}

/// What the browser offered since Tsundoku started, newest first.
#[tauri::command]
pub fn browser_seen(browser: State<'_, Browser>) -> Vec<SeenDownload> {
    browser
        .bridge
        .as_ref()
        .map(|bridge| bridge.seen())
        .unwrap_or_default()
}
