//! The watched sources' commands: `tsundoku_core`'s watched channels, playlists and accounts exposed to the UI, with
//! their changes sent as an event.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use tauri::http::{Request, Response, StatusCode, header};
use tauri::{AppHandle, Emitter, Manager, Runtime, State, UriSchemeContext, UriSchemeResponder};
use tsundoku_core::browsers::CookieSource;
use tsundoku_core::downloads::DownloadError;
use tsundoku_core::settings::{SourceScheduleOverride, WatchedSettings};
use tsundoku_core::watched::picture::{self, PictureCrop};
use tsundoku_core::watched::{
    AddedWatchedSource, ItemKey, NewWatchedSource, ScheduledCheckSummary, WatchedEditParams,
    WatchedError, WatchedFolderPreview, WatchedFolderPreviewRequest, WatchedListener,
    WatchedPickerBucket, WatchedProgressEvent, WatchedSource, WatchedSources, WatchedTickChange,
};

/// Sent with every watched source when they change.
const WATCHED_CHANGED_EVENT: &str = "watched-changed";
/// Sent when watched sources change from a scheduled background run (avoids yanking the UI from Sources to All New).
const WATCHED_SCHEDULED_CHANGED_EVENT: &str = "watched-scheduled-changed";
/// Sent with live listing progress while a watched source is checked.
const WATCHED_PROGRESS_EVENT: &str = "watched-progress";

type Watched<'a> = State<'a, Arc<WatchedSources>>;

/// Passes the watched sources' changes on to the UI as events.
pub struct EventListener {
    pub app: AppHandle,
}

impl WatchedListener for EventListener {
    fn changed(&self, sources: &[WatchedSource]) {
        let _ = self.app.emit(WATCHED_CHANGED_EVENT, sources);
    }

    fn changed_scheduled(&self, sources: &[WatchedSource]) {
        let _ = self.app.emit(WATCHED_SCHEDULED_CHANGED_EVENT, sources);
    }

    /// The marks on the browser's open pages say who is followed.
    fn followed_changed(&self) {
        crate::browser::notify_url_statuses_changed(&self.app);
    }

    fn progress(&self, event: &WatchedProgressEvent) {
        let _ = self.app.emit(WATCHED_PROGRESS_EVENT, event);
    }

    fn scheduled_found(&self, summary: ScheduledCheckSummary) {
        crate::background::watched_found(&self.app, summary.new_items, summary.sources);
    }
}

#[tauri::command]
pub fn watched_sources(watched: Watched<'_>) -> Result<Vec<WatchedSource>, WatchedError> {
    watched.list()
}

/// Watch, from the preview card's picker. The new source's ID and any items queued immediately.
#[tauri::command]
pub fn add_watched_source(
    watched: Watched<'_>,
    source: NewWatchedSource,
) -> Result<AddedWatchedSource, WatchedError> {
    watched.add_with_queued(source)
}

/// A source's custom Name (`None` for the site's name), Save In, Videos Start As, New Items Start (`None` for
/// Settings → Watched's), Unpack Archives (`None` for the rules', else Settings → Archives'), and Cookie Container.
#[tauri::command]
pub fn edit_watched_source(
    app: AppHandle,
    watched: Watched<'_>,
    id: i64,
    params: WatchedEditParams,
) -> Result<(), WatchedError> {
    watched.edit_source(id, params)?;
    crate::pause::changed(&app);
    Ok(())
}

/// Updates only the per-source check schedule override (`None` = Follow Global).
#[tauri::command]
pub fn set_watched_schedule_override(
    app: AppHandle,
    watched: Watched<'_>,
    id: i64,
    schedule_override: Option<SourceScheduleOverride>,
) -> Result<(), WatchedError> {
    watched.set_schedule_override(id, schedule_override)?;
    crate::pause::changed(&app);
    Ok(())
}

/// Updates only the cookie source of an existing watched source (`None` for Automatic).
#[tauri::command]
pub fn set_watched_cookie_source(
    watched: Watched<'_>,
    id: i64,
    cookie_source: Option<CookieSource>,
) -> Result<(), WatchedError> {
    watched.set_cookie_source(id, cookie_source)
}

/// Resolves a live Save In folder preview for a watched source or a listing being watched.
#[tauri::command]
pub fn preview_watched_folder(
    watched: Watched<'_>,
    request: WatchedFolderPreviewRequest,
) -> Result<Option<WatchedFolderPreview>, WatchedError> {
    watched.preview_folder(request)
}

/// Settings → Watched: what every source does unless it has its own choice.
#[tauri::command]
pub fn watched_options(watched: Watched<'_>) -> WatchedSettings {
    watched.options()
}

#[tauri::command]
pub fn save_watched_options(
    app: AppHandle,
    watched: Watched<'_>,
    options: WatchedSettings,
) -> Result<WatchedSettings, DownloadError> {
    let saved = watched.set_options(options)?;
    crate::pause::changed(&app);
    Ok(saved)
}

#[tauri::command]
pub fn remove_watched_source(watched: Watched<'_>, id: i64) -> Result<(), WatchedError> {
    watched.remove(id)
}

/// The pictures a source can show instead of its listing's: the listing's, then its items', newest first.
#[tauri::command]
pub fn watched_picture_choices(watched: Watched<'_>, id: i64) -> Result<Vec<String>, WatchedError> {
    watched.picture_choices(id)
}

/// Custom: one of the source's pictures, read from its site and kept, with the area of it to show.
#[tauri::command]
pub async fn pick_watched_picture(
    watched: Watched<'_>,
    id: i64,
    url: String,
    crop: PictureCrop,
) -> Result<(), WatchedError> {
    let watched = Arc::clone(&watched);
    tauri::async_runtime::spawn_blocking(move || {
        watched.pick_picture(id, &url, crop, &picture::download)
    })
    .await
    .unwrap_or_else(|error| {
        Err(WatchedError::Storage {
            detail: error.to_string(),
        })
    })
}

/// Another area of the picture picked for a source.
#[tauri::command]
pub fn crop_watched_picture(
    watched: Watched<'_>,
    id: i64,
    crop: PictureCrop,
) -> Result<(), WatchedError> {
    watched.crop_picture(id, crop)
}

/// Automatic: the source shows its listing's picture again.
#[tauri::command]
pub fn reset_watched_picture(watched: Watched<'_>, id: i64) -> Result<(), WatchedError> {
    watched.reset_picture(id)
}

/// The data folder's `pictures\`, for `serve_picture`.
pub struct PicturesFolder(pub PathBuf);

/// Serves a picture picked for a watched source to the window, at `picture://localhost/<name>`
/// (`http://picture.localhost/<name>` in WebView2), read off the async runtime's threads. Only names
/// `picture::file_name` gives are served, from the pictures folder alone, so the window can't read any other file.
pub fn serve_picture<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let folder = context
        .app_handle()
        .try_state::<PicturesFolder>()
        .map(|folder| folder.0.clone());
    let name = request.uri().path().trim_start_matches('/').to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let picture = folder
            .zip(picture::kind_of_file(&name))
            .and_then(|(folder, kind)| {
                fs::read(folder.join(&name)).ok().map(|bytes| (kind, bytes))
            });
        let response = match picture {
            // A picture's name changes with the picture, so it never goes stale.
            Some((kind, bytes)) => Response::builder()
                .header(header::CONTENT_TYPE, kind.content_type())
                .header(header::CACHE_CONTROL, "max-age=31536000, immutable")
                .body(bytes),
            None => Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(Vec::new()),
        };
        if let Ok(response) = response {
            responder.respond(response);
        }
    });
}

/// Check Now: the check runs in the background, and `watched-changed` tells when it ends.
#[tauri::command]
pub fn check_watched_source(watched: Watched<'_>, id: i64) -> Result<(), WatchedError> {
    watched.check(id)
}

/// Check All: each of these sources is checked in the background, one after the other in this order.
#[tauri::command]
pub fn check_watched_sources(watched: Watched<'_>, ids: Vec<i64>) -> Result<(), WatchedError> {
    watched.check_many(&ids)
}

#[tauri::command]
pub fn set_watched_source_disabled(
    watched: Watched<'_>,
    id: i64,
    disabled: bool,
) -> Result<(), WatchedError> {
    watched.set_disabled(id, disabled)
}

/// Wake Up: a dormant source goes back among the others.
#[tauri::command]
pub fn wake_watched_source(watched: Watched<'_>, id: i64) -> Result<(), WatchedError> {
    watched.wake_up(id)
}

#[tauri::command]
pub fn set_watched_source_pinned(
    watched: Watched<'_>,
    id: i64,
    pinned: bool,
) -> Result<(), WatchedError> {
    watched.set_pinned(id, pinned)
}

#[tauri::command]
pub fn set_watched_site_disabled(
    watched: Watched<'_>,
    site_name: String,
    disabled: bool,
) -> Result<WatchedSettings, DownloadError> {
    watched.set_site_disabled(&site_name, disabled)
}

/// Download Selected: the picked items are queued and the new ones of `skipped` (the picker's other items shown) are
/// skipped; or Download on skipped items, with none skipped. How many were queued.
#[tauri::command]
pub fn download_watched_items(
    watched: Watched<'_>,
    id: i64,
    items: Vec<ItemKey>,
    skipped: Vec<ItemKey>,
    qualities: Option<Vec<tsundoku_core::formats::ItemQuality>>,
) -> Result<usize, WatchedError> {
    watched.download_with_qualities(id, &items, &skipped, &qualities.unwrap_or_default())
}

/// Skip All: these items of the source, those the picker shows, are skipped.
#[tauri::command]
pub fn skip_watched_items(
    watched: Watched<'_>,
    id: i64,
    items: Vec<ItemKey>,
) -> Result<(), WatchedError> {
    watched.skip(id, &items)
}

/// All New Items' Download Selected: the picked new items of every source, each with its source's folder and preset,
/// and the new ones of `skipped` skipped. How many were queued.
#[tauri::command]
pub fn download_new_watched_items(
    watched: Watched<'_>,
    items: Vec<ItemKey>,
    skipped: Vec<ItemKey>,
    qualities: Option<Vec<tsundoku_core::formats::ItemQuality>>,
) -> Result<usize, WatchedError> {
    watched.download_new_with_qualities(&items, &skipped, &qualities.unwrap_or_default())
}

/// All New Items' Skip All: these items, those it shows, are skipped in every source where they're new.
#[tauri::command]
pub fn skip_new_watched_items(
    watched: Watched<'_>,
    items: Vec<ItemKey>,
) -> Result<(), WatchedError> {
    watched.skip_new(&items)
}

/// Skip Selected inside a source's Requires Subscription: moves these locked items to Skipped Before.
#[tauri::command]
pub fn skip_locked_watched_items(
    watched: Watched<'_>,
    id: i64,
    items: Vec<ItemKey>,
) -> Result<(), WatchedError> {
    watched.skip_locked(id, &items)
}

/// All New Items' Requires Subscription Download Selected: queues each picked locked item once from the first source
/// that has it, leaving unticked items under Requires Subscription. How many were queued.
#[tauri::command]
pub fn download_locked_watched_items(
    watched: Watched<'_>,
    items: Vec<ItemKey>,
    qualities: Option<Vec<tsundoku_core::formats::ItemQuality>>,
) -> Result<usize, WatchedError> {
    watched.download_locked_with_qualities(&items, &qualities.unwrap_or_default())
}

/// All New Items' Requires Subscription Skip Selected: moves these locked items to Skipped Before across sources.
#[tauri::command]
pub fn skip_locked_all_watched_items(
    watched: Watched<'_>,
    items: Vec<ItemKey>,
) -> Result<(), WatchedError> {
    watched.skip_locked_all(&items)
}

/// Saves manual picker ticks (`picked`) for items in `bucket`, syncing matching items across watched sources.
#[tauri::command]
pub fn save_watched_ticks(
    watched: Watched<'_>,
    bucket: WatchedPickerBucket,
    changes: Vec<WatchedTickChange>,
) -> Result<(), WatchedError> {
    watched.set_picked(bucket, &changes)
}
