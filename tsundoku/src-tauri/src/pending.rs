//! The pending links' commands: `tsundoku_core`'s pending links exposed to the UI, with their changes sent as an
//! event.

use std::path::Path;
use std::sync::Arc;

use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Emitter, Manager, State};
use tsundoku_core::browsers::CookieSource;
use tsundoku_core::downloads::DownloadError;
use tsundoku_core::found_links::{self, FoundLinks};
use tsundoku_core::listing::{ListingKind, ListingMore, MoreRead};
use tsundoku_core::metadata::VideoInfo;
use tsundoku_core::passwords::Password;
use tsundoku_core::pending::files::{self, LinkFileError, LinkFileKind};
use tsundoku_core::pending::{
    AddedLinks, LoadMoreState, PendingLink, PendingLinks, PendingListener, PendingLoadMoreEvent,
    PendingLoadMoreStatus,
};
use tsundoku_core::preview::PreviewService;
use tsundoku_core::settings::AddingSettings;

use crate::{background, click_n_load, pause};

/// Sent with every pending link when they change.
const PENDING_CHANGED_EVENT: &str = "pending-changed";
/// Sent with the options when how links get added changes, such as from the tray's Watch Clipboard.
const ADDING_OPTIONS_CHANGED_EVENT: &str = "adding-options-changed";
/// Sent when an incoming link folds into an existing Pending or Queue item as an alternate mirror.
const MIRROR_FOLDED_EVENT: &str = "mirror-folded";
/// Sent with live events while a Pending link runs background Load More / Load New / Load All.
const PENDING_LOAD_MORE_EVENT: &str = "pending-load-more";

type Pending<'a> = State<'a, Arc<PendingLinks>>;

/// Passes the pending links' changes on to the UI as events, and to the tray and notifications.
pub struct EventListener {
    pub app: AppHandle,
}

impl PendingListener for EventListener {
    fn changed(&self, links: &[PendingLink]) {
        let _ = self.app.emit(PENDING_CHANGED_EVENT, links);
        background::pending_changed(&self.app, links);
        crate::browser::notify_url_statuses_changed(&self.app);
    }

    fn copied_link_read(&self, video: &VideoInfo, started: bool) {
        background::copied_link_read(&self.app, &video.title, started);
    }

    fn copied_link_to_pick(&self, link: &str, listing: Option<ListingKind>) {
        background::copied_link_to_pick(&self.app, link, listing);
    }

    fn options_changed(&self, options: &AddingSettings) {
        let _ = self.app.emit(ADDING_OPTIONS_CHANGED_EVENT, options);
        background::watching_changed(&self.app, options.watch_clipboard);
        // Switching Watch Clipboard ends its pause.
        pause::changed(&self.app);
    }

    fn mirror_folded(&self, folded: &tsundoku_core::mirrors::FoldedMirror) {
        let _ = self.app.emit(MIRROR_FOLDED_EVENT, folded);
    }

    fn load_more_event(&self, event: &PendingLoadMoreEvent) {
        let _ = self.app.emit(PENDING_LOAD_MORE_EVENT, event);
    }
}

#[tauri::command]
pub fn pending_links(pending: Pending<'_>) -> Vec<PendingLink> {
    pending.list()
}

/// The links in typed or dropped text, so the app can tell one link from several, and its magnet links, which go to
/// the torrents.
#[tauri::command]
pub fn links_in_text(text: String) -> FoundLinks {
    found_links::found_in_text(&text)
}

/// The links in text that came off the clipboard without being read first (Paste Link's, and Ctrl+V's outside a text
/// field), and its magnet links.
#[tauri::command]
pub fn links_in_copy(text: String) -> FoundLinks {
    found_links::found_in_copy(&text)
}

/// The header that names a dropped file for `links_in_link_file`: the name as a JSON string with every character
/// past ASCII escaped, since a header value is ASCII.
const LINK_FILE_NAME_HEADER: &str = "tsundoku-file-name";

/// Whether a dropped file can be read, and as what, from its name and size, before the UI reads it: a file of links,
/// or a .torrent file, which the UI adds to the torrents.
#[tauri::command]
pub fn check_link_file(name: String, size: u64) -> Result<LinkFileKind, LinkFileError> {
    files::check(&name, size)
}

/// The links and magnet links in a dropped file: its bytes as the request's body, its name in
/// `LINK_FILE_NAME_HEADER`.
#[tauri::command]
pub fn links_in_link_file(request: Request<'_>) -> Result<FoundLinks, LinkFileError> {
    let name = request
        .headers()
        .get(LINK_FILE_NAME_HEADER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| serde_json::from_str::<String>(value).ok())
        .unwrap_or_default();
    let bytes = match request.body() {
        InvokeBody::Raw(bytes) => bytes.as_slice(),
        InvokeBody::Json(_) => &[],
    };
    files::found_in_file(&name, bytes)
}

#[tauri::command]
pub fn add_pending_links(
    pending: Pending<'_>,
    links: Vec<String>,
    package_id: Option<i64>,
) -> Result<AddedLinks, DownloadError> {
    pending.add_with_package(&links, package_id)
}

/// The links and magnet links in a file chosen on this PC, read off the main thread since it can be several
/// megabytes.
#[tauri::command]
pub async fn links_in_file_at(path: String) -> Result<FoundLinks, LinkFileError> {
    let name = path.clone();
    tauri::async_runtime::spawn_blocking(move || files::found_in_path(Path::new(&path)))
        .await
        .unwrap_or_else(|error| {
            Err(LinkFileError::Unreadable {
                name,
                detail: error.to_string(),
            })
        })
}

/// The text on the clipboard, for Paste Link and the empty views' Paste, which add the links in it.
#[tauri::command]
pub fn clipboard_text() -> Option<String> {
    tsundoku_core::clipboard::copied_text()
}

/// Adds the links read from files dropped on the window: they're checked as copied links are, and those with
/// nothing to download leave once read.
#[tauri::command]
pub fn add_pending_links_from_files(
    pending: Pending<'_>,
    links: Vec<String>,
) -> Result<AddedLinks, DownloadError> {
    pending.add_from_files(&links)
}

/// Removes links, and answers how many: Undo puts them back (`restore_removed_pending_links`).
#[tauri::command]
pub fn remove_pending_links(pending: Pending<'_>, ids: Vec<i64>) -> Result<usize, DownloadError> {
    pending.remove(&ids)
}

/// Undo for the last removal.
#[tauri::command]
pub fn restore_removed_pending_links(pending: Pending<'_>) -> Result<(), DownloadError> {
    pending.restore_removed().map(|_| ())
}

#[tauri::command]
pub fn removed_links_count(pending: Pending<'_>) -> Result<u32, DownloadError> {
    pending.removed_links_count()
}

#[tauri::command]
pub fn clear_removed_links(pending: Pending<'_>) -> Result<u32, DownloadError> {
    pending.clear_removed_links()
}

#[tauri::command]
pub fn read_pending_link_again(pending: Pending<'_>, id: i64) -> Result<(), DownloadError> {
    pending.read_again(id)
}

#[tauri::command]
pub fn switch_pending_mirror(
    pending: Pending<'_>,
    id: i64,
    mirror_url: String,
) -> Result<(), DownloadError> {
    pending.switch_mirror(id, &mirror_url)
}

#[tauri::command]
pub fn try_next_pending_mirror(pending: Pending<'_>, id: i64) -> Result<(), DownloadError> {
    pending.try_next_mirror(id)
}

/// Unlock, for a link that needs a password: it's read again with it.
#[tauri::command]
pub fn unlock_pending_link(
    pending: Pending<'_>,
    id: i64,
    password: String,
) -> Result<(), DownloadError> {
    let password = Password::new(password).ok_or(DownloadError::WrongState)?;
    pending.unlock(id, password)
}

/// A channel, playlist or account pasted or dropped in the window: it waits in Pending's Needs Attention to be picked
/// from, and the answer is its ID there, for the picker.
#[tauri::command]
pub fn add_link_to_pick(
    pending: Pending<'_>,
    link: String,
    cookie_source: Option<CookieSource>,
) -> Result<i64, DownloadError> {
    pending.add_to_pick_with_source(&link, cookie_source.as_ref())
}

/// Picks the unified browser cookie source for a Pending link, forgetting any stale cached listing if it changed.
#[tauri::command]
pub fn set_pending_cookie_source(
    pending: Pending<'_>,
    previews: State<'_, Arc<PreviewService>>,
    id: i64,
    cookie_source: Option<CookieSource>,
) -> Result<(), DownloadError> {
    if pending.set_cookie_source(id, cookie_source)? {
        previews
            .forget_pending_listing(id)
            .map_err(|error| DownloadError::Storage {
                detail: error.to_string(),
            })?;
        pending.listings_changed();
    }
    Ok(())
}

/// A link that needs picking was dealt with in the preview card's picker (items picked from it joined the queue, or
/// it's watched now): it leaves Pending.
#[tauri::command]
pub fn pending_link_picked(pending: Pending<'_>, id: i64) -> Result<(), DownloadError> {
    pending.picked(id)
}

/// Picks which files of a read post one link downloads, by their number in the post.
#[tauri::command]
pub fn set_pending_post_files(
    pending: Pending<'_>,
    id: i64,
    picked: Vec<u32>,
) -> Result<(), DownloadError> {
    pending.set_post_files(id, &picked)
}

/// Picks which files of a read shared folder one link downloads, by their place in its list, from 0.
#[tauri::command]
pub fn set_pending_shared_files(
    pending: Pending<'_>,
    id: i64,
    picked: Vec<u32>,
) -> Result<(), DownloadError> {
    pending.set_shared_files(id, &picked)
}

/// Inspects a Ready direct HTTP `.zip` pending link via HTTP `Range` requests on demand (`TSUN-130`).
#[tauri::command]
pub async fn inspect_pending_remote_zip(
    app: AppHandle,
    id: i64,
) -> Result<tsundoku_core::remote_zip::RemoteZipInspectOutcome, DownloadError> {
    tauri::async_runtime::spawn_blocking(move || {
        let pending = app.state::<Arc<PendingLinks>>();
        pending.inspect_remote_zip(id)
    })
    .await
    .unwrap_or_else(|error| {
        Err(DownloadError::Storage {
            detail: error.to_string(),
        })
    })
}

/// Picks one link's folder, or `None` for the one the rules give.
#[tauri::command]
pub fn set_pending_folder(
    pending: Pending<'_>,
    id: i64,
    folder: Option<String>,
) -> Result<(), DownloadError> {
    pending.set_folder(id, folder)
}

/// Picks the rule that decides first what it sets for one link, by its ID, or `None` for the rules as usual.
#[tauri::command]
pub fn set_pending_rule(
    pending: Pending<'_>,
    id: i64,
    rule_id: Option<String>,
) -> Result<(), DownloadError> {
    pending.set_rule(id, rule_id)
}

/// Picks one link's preset, or `None` for the one picked for them all.
#[tauri::command]
pub fn set_pending_preset(
    pending: Pending<'_>,
    id: i64,
    preset_id: Option<String>,
) -> Result<(), DownloadError> {
    pending.set_preset(id, preset_id)
}

/// Picks one folder for every eligible link in `ids`, or `None` for the one the rules give.
#[tauri::command]
pub fn set_pending_folders(
    pending: Pending<'_>,
    ids: Vec<i64>,
    folder: Option<String>,
) -> Result<(), DownloadError> {
    pending.set_folders(&ids, folder).map(|_| ())
}

/// Picks one rule for every eligible link in `ids`, or `None` for the matching rules.
#[tauri::command]
pub fn set_pending_rules(
    pending: Pending<'_>,
    ids: Vec<i64>,
    rule_id: Option<String>,
) -> Result<(), DownloadError> {
    pending.set_rules(&ids, rule_id).map(|_| ())
}

/// Picks one preset for every eligible video link in `ids`, or `None` for the one picked for them all.
#[tauri::command]
pub fn set_pending_presets(
    pending: Pending<'_>,
    ids: Vec<i64>,
    preset_id: Option<String>,
) -> Result<(), DownloadError> {
    pending.set_presets(&ids, preset_id).map(|_| ())
}

/// Renames a Pending link before it starts (`None` resets to its original title; `Some(name)` sets a custom stem/folder).
#[tauri::command]
pub fn rename_pending_link(
    pending: Pending<'_>,
    id: i64,
    name: String,
) -> Result<(), DownloadError> {
    pending.rename(id, Some(name))
}

/// Queues background initial-page pre-fetching for `ids` (`NeedsPicking` entries). Returns how many were queued.
#[tauri::command]
pub fn prefetch_pending_links(pending: Pending<'_>, ids: Vec<i64>, force_refresh: bool) -> usize {
    pending.prefetch(&ids, force_refresh)
}

/// Cancels queued or active background pre-fetching for `ids`.
#[tauri::command]
pub fn cancel_pending_prefetch(pending: Pending<'_>, ids: Vec<i64>) {
    pending.cancel_prefetch(&ids);
}

/// Queues background Load More / Load New / Load All for a `NeedsPicking` Pending profile.
#[tauri::command]
pub fn load_more_pending_listing(
    pending: Pending<'_>,
    id: i64,
    more: ListingMore,
    read: MoreRead,
) -> Result<LoadMoreState, DownloadError> {
    pending.load_more(id, more, read)
}

/// Cancels queued or active background Load More / Load New / Load All jobs for `ids`, keeping saved items.
#[tauri::command]
pub fn cancel_pending_load_more(pending: Pending<'_>, ids: Vec<i64>) {
    pending.cancel_load_more(&ids);
}

/// Returns the live status of a queued or active background Load More job for picker re-attachment.
#[tauri::command]
pub fn pending_load_more_status(pending: Pending<'_>, id: i64) -> Option<PendingLoadMoreStatus> {
    pending.load_more_status(id)
}

/// Starts links: those read join the queue, the others once they're read.
#[tauri::command]
pub fn start_pending_links(
    pending: Pending<'_>,
    ids: Vec<i64>,
    preset_id: String,
) -> Result<(), DownloadError> {
    pending.start(&ids, &preset_id)
}

/// Starts one ready video link using a one-off `QualitySelection` (`TSUN-113`).
#[tauri::command]
pub fn start_pending_link_with_quality(
    pending: Pending<'_>,
    id: i64,
    preset_id: String,
    quality: tsundoku_core::formats::QualitySelection,
) -> Result<(), DownloadError> {
    pending.start_with_quality(id, &preset_id, quality)
}

/// How links get added besides pasting them: the clipboard watcher, the clipboard shortcut, Download Right Away and
/// notifications.
#[tauri::command]
pub fn adding_options(pending: Pending<'_>) -> AddingSettings {
    pending.options()
}

/// Saves how links get added, first asking Windows for a newly picked clipboard shortcut: when another app has it,
/// nothing is saved and the error says so.
#[tauri::command]
pub fn save_adding_options(
    app: AppHandle,
    pending: Pending<'_>,
    options: AddingSettings,
) -> Result<AddingSettings, DownloadError> {
    let mut options = options;
    options.custom_notifications = options.desktop_notification_mode
        == tsundoku_core::settings::DesktopNotificationMode::Custom;
    let previous = pending.options().clipboard_shortcut;
    background::change_clipboard_shortcut(&app, previous, options.clipboard_shortcut)?;
    let saved = pending.set_options(options)?;
    background::sync_notification_config(&app, &saved);
    if let Some(browser) = app.try_state::<crate::browser::Browser>() {
        browser.custom_notifications_changed(saved.custom_notifications);
    }
    // Listens or stops as the setting says, and listens again after the port was taken (Settings' Try Again).
    click_n_load::apply(&app, saved.click_n_load);
    Ok(saved)
}
