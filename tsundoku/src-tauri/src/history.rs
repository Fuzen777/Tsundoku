//! The preview and history commands: `tsundoku_core`'s preview service and history exposed to the UI, and the
//! `thumbnail` protocol that shows it the history's kept thumbnails.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use tauri::http::{Request, Response, StatusCode, header};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, Runtime, State, UriSchemeContext, UriSchemeResponder};
use tsundoku_core::browsers::CookieSource;
use tsundoku_core::data_folder::{DataPaths, HistoryData};
use tsundoku_core::downloads::DownloadQueue;
use tsundoku_core::formats::{VideoFormats, VideoFormatsParams};
use tsundoku_core::history::{
    History, HistoryError, HistoryExportFormat, HistoryFile, HistoryFilters, HistoryGroupCount,
    HistoryInsights, HistoryPage, HistoryQuery, HistorySize, PastDownload, folder_count,
};
use tsundoku_core::listing::saved::{SavedPendingListing, SavedTicks};
use tsundoku_core::listing::{self, ListingKind, ListingMore, ListingProgress, MoreRead};
use tsundoku_core::metadata::PreviewError;
use tsundoku_core::passwords::Password;
use tsundoku_core::pending::PendingLinks;
use tsundoku_core::preview::{LinkPreview, MoreEvent, PreviewDeps, PreviewParams, PreviewService};
use tsundoku_core::preview_thumbnails::PreviewThumbnails;
use tsundoku_core::relocate::MovedFiles;
use tsundoku_core::settings::{Settings, SettingsStore};
use tsundoku_core::site_icons::SiteIcons;
use tsundoku_core::tools::ToolManager;
use tsundoku_core::watched::{ItemKey, WatchedSources};
use tsundoku_core::{creator_pictures, site_pictures, thumbnails};

use crate::{DataFolder, shell};

/// What a link is, for the preview card: a video or post, or a channel's, playlist's or account's items.
#[tauri::command]
pub async fn fetch_preview(
    app: AppHandle,
    link: String,
    params: Option<PreviewParams>,
    on_progress: Channel<ListingProgress>,
) -> Result<LinkPreview, PreviewError> {
    let params = params.unwrap_or_default();
    // yt-dlp takes seconds to answer: off the async runtime's threads, which must never block.
    let password = params.password.and_then(Password::new);
    let pending_id = params.pending_id;
    let cookie_source = params.cookie_source.and_then(CookieSource::normalized);
    tauri::async_runtime::spawn_blocking(move || {
        let tools = app.state::<Arc<ToolManager>>();
        let history = app.state::<Arc<History>>();
        let previews = app.state::<Arc<PreviewService>>();
        let queue = app.state::<Arc<DownloadQueue>>();
        let watched = app.state::<Arc<WatchedSources>>();
        let pending = app.state::<Arc<PendingLinks>>();
        if let Some(id) = pending_id {
            pending.cancel_prefetch(&[id]);
        }
        let rule_id = pending_id.and_then(|id| pending.rule_id_of(id));
        let mut preview = previews.fetch_with_progress(
            PreviewDeps {
                tools: &tools,
                history: &history,
                queue: &queue,
            },
            &link,
            password,
            pending_id,
            cookie_source.as_ref(),
            rule_id.as_deref(),
            &|progress| {
                let _ = on_progress.send(progress);
            },
        )?;
        // When previewing a fresh single link, fold into an existing Pending/Queue item instead of duplicating.
        if pending_id.is_none()
            && let LinkPreview::Video(ref video_preview) = preview
        {
            if let Ok(Some(folded)) =
                queue.fold_mirror_for_video(&video_preview.video, &video_preview.mirrors)
            {
                return Ok(LinkPreview::FoldedMirror(folded));
            }
            if let Ok(Some(folded)) =
                pending.fold_mirror_for_video(&video_preview.video, &video_preview.mirrors)
            {
                return Ok(LinkPreview::FoldedMirror(folded));
            }
        }
        // A watched listing's Skipped Before starts unticked in its picker too.
        if let LinkPreview::Listing { listing, skipped } = &mut preview {
            append_watched_skipped(&watched, skipped, &listing.url, cookie_source.as_ref());
            if pending_id.is_some() {
                pending.listings_changed();
            }
        }
        Ok(preview)
    })
    .await
    .unwrap_or_else(|error| {
        Err(PreviewError::Failed {
            detail: error.to_string(),
        })
    })
}

/// Returns cached format choices for `video` when present, or fetches fresh stream metadata via `yt-dlp`.
#[tauri::command]
pub async fn video_formats(
    app: AppHandle,
    params: VideoFormatsParams,
) -> Result<VideoFormats, PreviewError> {
    let VideoFormatsParams {
        video,
        password,
        cookie_source,
        rule_id,
        refresh,
    } = params;
    let password = password.and_then(Password::new);
    let cookie_source = cookie_source.and_then(CookieSource::normalized);
    tauri::async_runtime::spawn_blocking(move || {
        let tools = app.state::<Arc<ToolManager>>();
        let history = app.state::<Arc<History>>();
        let previews = app.state::<Arc<PreviewService>>();
        let queue = app.state::<Arc<DownloadQueue>>();
        previews.video_formats(
            PreviewDeps {
                tools: &tools,
                history: &history,
                queue: &queue,
            },
            &video,
            password.as_ref(),
            cookie_source.as_ref(),
            rule_id.as_deref(),
            refresh.unwrap_or(false),
        )
    })
    .await
    .unwrap_or_else(|error| {
        Err(PreviewError::Failed {
            detail: error.to_string(),
        })
    })
}

/// Cancels any in-flight `video_formats` lookup.
#[tauri::command]
pub fn cancel_video_formats(previews: State<'_, Arc<PreviewService>>) {
    previews.cancel_formats();
}

/// Opens a Pending link's saved listing from disk with zero network calls, returning `None` if it has not been
/// fetched and saved yet.
#[tauri::command]
pub async fn open_pending_listing(
    app: AppHandle,
    id: i64,
) -> Result<Option<SavedPendingListing>, PreviewError> {
    tauri::async_runtime::spawn_blocking(move || {
        let history = app.state::<Arc<History>>();
        let previews = app.state::<Arc<PreviewService>>();
        let queue = app.state::<Arc<DownloadQueue>>();
        let watched = app.state::<Arc<WatchedSources>>();
        let pending = app.state::<Arc<PendingLinks>>();
        pending.cancel_prefetch(&[id]);
        let Some(mut saved) = previews.open_pending_listing(&history, &queue, id)? else {
            return Ok(None);
        };
        let source = pending.cookie_source_of(id);
        append_watched_skipped(
            &watched,
            &mut saved.skipped,
            &saved.listing.url,
            source.as_ref(),
        );
        Ok(Some(saved))
    })
    .await
    .unwrap_or_else(|error| {
        Err(PreviewError::Failed {
            detail: error.to_string(),
        })
    })
}

/// Fetches the newest page of a Pending link's listing from the site and merges it on top of its saved listing
/// without dropping older saved items or manual ticks.
#[tauri::command]
pub async fn refresh_pending_listing(
    app: AppHandle,
    id: i64,
    link: String,
    cookie_source: Option<CookieSource>,
    on_progress: Channel<ListingProgress>,
) -> Result<SavedPendingListing, PreviewError> {
    tauri::async_runtime::spawn_blocking(move || {
        let tools = app.state::<Arc<ToolManager>>();
        let history = app.state::<Arc<History>>();
        let previews = app.state::<Arc<PreviewService>>();
        let queue = app.state::<Arc<DownloadQueue>>();
        let watched = app.state::<Arc<WatchedSources>>();
        let pending = app.state::<Arc<PendingLinks>>();
        pending.cancel_prefetch(&[id]);
        pending.cancel_load_more(&[id]);
        let source = cookie_source
            .and_then(CookieSource::normalized)
            .or_else(|| pending.cookie_source_of(id));
        let rule_id = pending.rule_id_of(id);
        let mut saved = previews.refresh_pending_listing_with_progress(
            PreviewDeps {
                tools: &tools,
                history: &history,
                queue: &queue,
            },
            id,
            &link,
            source.as_ref(),
            rule_id.as_deref(),
            &|progress| {
                let _ = on_progress.send(progress);
            },
        )?;
        append_watched_skipped(
            &watched,
            &mut saved.skipped,
            &saved.listing.url,
            source.as_ref(),
        );
        pending.listings_changed();
        Ok(saved)
    })
    .await
    .unwrap_or_else(|error| {
        Err(PreviewError::Failed {
            detail: error.to_string(),
        })
    })
}

/// Persists the listing most recently shown on the preview card under `id` once `add_link_to_pick` assigns it.
#[tauri::command]
pub fn attach_pending_listing(
    previews: State<'_, Arc<PreviewService>>,
    pending: State<'_, Arc<PendingLinks>>,
    id: i64,
) -> Result<(), PreviewError> {
    pending.cancel_prefetch(&[id]);
    if previews.attach_pending_listing(id)? {
        pending.listings_changed();
    }
    Ok(())
}

/// Saves manual picker ticks for a Pending link so they survive restarts.
#[tauri::command]
pub fn save_pending_listing_ticks(
    previews: State<'_, Arc<PreviewService>>,
    pending: State<'_, Arc<PendingLinks>>,
    id: i64,
    ticks: SavedTicks,
) -> Result<(), PreviewError> {
    previews.save_pending_ticks(id, &ticks)?;
    pending.listings_changed();
    Ok(())
}

fn append_watched_skipped(
    watched: &WatchedSources,
    skipped: &mut Vec<ItemKey>,
    url: &str,
    cookie_source: Option<&CookieSource>,
) {
    for key in watched
        .skipped_at_in(url, cookie_source)
        .unwrap_or_default()
    {
        if !skipped.contains(&key) {
            skipped.push(key);
        }
    }
}

/// A listing's picker downloaded what was ticked (`picked`) and left `skipped` unticked: the listing (its page) keeps
/// them skipped for its picker's next time, and the source watching it, if any, skips those still new.
#[tauri::command]
pub fn skip_listing_items(
    previews: State<'_, Arc<PreviewService>>,
    watched: State<'_, Arc<WatchedSources>>,
    listing: String,
    skipped: Vec<ItemKey>,
    picked: Vec<ItemKey>,
    cookie_source: Option<CookieSource>,
) -> Result<(), PreviewError> {
    previews.record_skipped(&listing, &skipped, &picked)?;
    watched
        .skip_at_in(&listing, cookie_source.as_ref(), &skipped)
        .map_err(|error| PreviewError::Failed {
            detail: error.to_string(),
        })
}

/// The files of a post its downloads left out, by number, or `None` when there were none (or no download).
#[tauri::command]
pub fn left_out_files(
    history: State<'_, Arc<History>>,
    video: tsundoku_core::metadata::VideoInfo,
) -> Result<Option<Vec<u32>>, HistoryError> {
    history.left_out_files(&video)
}

/// The files of a shared folder its downloads didn't take, by their place in its list, or `None` when there were
/// none (or no download).
#[tauri::command]
pub fn left_out_shared_files(
    history: State<'_, Arc<History>>,
    video: tsundoku_core::metadata::VideoInfo,
) -> Result<Option<Vec<u32>>, HistoryError> {
    history.left_out_shared_files(&video)
}

/// Inspects a direct HTTP `.zip` archive's Central Directory via HTTP `Range` requests on demand (`TSUN-130`).
#[tauri::command]
pub async fn inspect_remote_zip(
    mut video: tsundoku_core::metadata::VideoInfo,
    cookie_source: Option<CookieSource>,
) -> Result<tsundoku_core::remote_zip::RemoteZipInspectOutcome, PreviewError> {
    let cookie_source = cookie_source.and_then(CookieSource::normalized);
    tauri::async_runtime::spawn_blocking(move || {
        let cookie_header = cookie_source.as_ref().and_then(|source| {
            tsundoku_core::browsers::firefox_cookie_header_for_source(
                &video.url,
                None,
                Some(source),
            )
        });
        tsundoku_core::remote_zip::inspect_video(
            &mut video,
            cookie_header.as_deref(),
            &tsundoku_core::cancel::CancelToken::new(),
        )
    })
    .await
    .unwrap_or_else(|error| {
        Err(PreviewError::Failed {
            detail: error.to_string(),
        })
    })
}

#[tauri::command]
pub fn cancel_preview(previews: State<'_, Arc<PreviewService>>) {
    previews.cancel();
}

/// The items after those a listing on the preview card has: the next ones (Load More), on until enough new ones (Load
/// New) or all the rest (Load All), as `read` says, sent over `on_event` a batch at a time as they're read, with when
/// the site makes the read wait and when it goes on. Ends once they're read, or with why it stopped.
#[tauri::command]
pub async fn load_more_of_listing(
    app: AppHandle,
    more: ListingMore,
    read: MoreRead,
    pending_id: Option<i64>,
    on_event: Channel<MoreEvent>,
) -> Result<(), PreviewError> {
    // Reading takes seconds to hours: off the async runtime's threads, which must never block.
    tauri::async_runtime::spawn_blocking(move || {
        let tools = app.state::<Arc<ToolManager>>();
        let history = app.state::<Arc<History>>();
        let previews = app.state::<Arc<PreviewService>>();
        let queue = app.state::<Arc<DownloadQueue>>();
        let pending = app.state::<Arc<PendingLinks>>();
        previews.fetch_more(
            PreviewDeps {
                tools: &tools,
                history: &history,
                queue: &queue,
            },
            &more,
            read,
            pending_id,
            &|event| {
                if pending_id.is_some() && matches!(event, MoreEvent::Items { .. }) {
                    pending.listings_changed();
                }
                // Only fails once the window is gone, which ends the app.
                let _ = on_event.send(event);
            },
        )
    })
    .await
    .unwrap_or_else(|error| {
        Err(PreviewError::Failed {
            detail: error.to_string(),
        })
    })
}

/// How many items a listing on the preview card holds in all, when its first read didn't say and another read can (a
/// YouTube channel's videos), for Load All to say how many it would list; `None` when no read can.
#[tauri::command]
pub async fn count_listing(
    tools: State<'_, Arc<ToolManager>>,
    previews: State<'_, Arc<PreviewService>>,
    queue: State<'_, Arc<DownloadQueue>>,
    pending: State<'_, Arc<PendingLinks>>,
    more: ListingMore,
    pending_id: Option<i64>,
) -> Result<Option<u32>, PreviewError> {
    let (tools, previews, queue, pending) = (
        Arc::clone(&tools),
        Arc::clone(&previews),
        Arc::clone(&queue),
        Arc::clone(&pending),
    );
    // yt-dlp takes seconds: off the async runtime's threads, which must never block.
    tauri::async_runtime::spawn_blocking(move || {
        let count = previews.count_more(&tools, &queue, &more, pending_id)?;
        if count.is_some() && pending_id.is_some() {
            pending.listings_changed();
        }
        Ok(count)
    })
    .await
    .unwrap_or_else(|error| {
        Err(PreviewError::Failed {
            detail: error.to_string(),
        })
    })
}

/// Stops Load More, Load New or Load All, keeping what was read.
#[tauri::command]
pub fn cancel_loading_more(previews: State<'_, Arc<PreviewService>>) {
    previews.cancel_more();
}

/// Whether a link is a channel, playlist or account, from its address alone, for the preview card to say what it's
/// reading while it does.
#[tauri::command]
pub fn listing_kind(link: String) -> Option<ListingKind> {
    listing::kind_of(&link)
}

/// Opens a downloaded file in its default app. The UI names the download, never a path, so it can't open anything
/// else. Off the window's thread, like every command that opens something (`shell`).
#[tauri::command]
pub async fn open_download(
    history: State<'_, Arc<History>>,
    download_id: i64,
) -> Result<(), HistoryError> {
    let history = Arc::clone(&history);
    blocking(move || {
        let path = history.open_target(download_id)?;
        shell::open_file(&path).map_err(open_failed)
    })
    .await
}

/// Opens the download's folder in the default folder app, with the file selected (`shell::show_in_folders`).
#[tauri::command]
pub async fn show_download_in_folder(
    history: State<'_, Arc<History>>,
    download_id: i64,
) -> Result<(), HistoryError> {
    let history = Arc::clone(&history);
    blocking(move || {
        let path = history.download_path(download_id)?;
        shell::show_in_folders(&[path]).map_err(open_failed)
    })
    .await
}

/// Every file of a download, for a post's list of files. Off the async runtime's threads, since it checks each
/// file still exists.
#[tauri::command]
pub async fn download_files(
    history: State<'_, Arc<History>>,
    download_id: i64,
) -> Result<Vec<HistoryFile>, HistoryError> {
    let history = Arc::clone(&history);
    tauri::async_runtime::spawn_blocking(move || history.files_of(download_id))
        .await
        .unwrap_or_else(|error| {
            Err(HistoryError::Database {
                detail: error.to_string(),
            })
        })
}

/// Opens one file of a download, by its place in `download_files`, in its default app.
#[tauri::command]
pub async fn open_download_file(
    history: State<'_, Arc<History>>,
    download_id: i64,
    position: u32,
) -> Result<(), HistoryError> {
    let history = Arc::clone(&history);
    blocking(move || {
        let path = history.file_path(download_id, position)?;
        shell::open_file(&path).map_err(open_failed)
    })
    .await
}

/// Opens one file's folder in the default folder app, with the file selected.
#[tauri::command]
pub async fn show_download_file_in_folder(
    history: State<'_, Arc<History>>,
    download_id: i64,
    position: u32,
) -> Result<(), HistoryError> {
    let history = Arc::clone(&history);
    blocking(move || {
        let path = history.file_path(download_id, position)?;
        shell::show_in_folders(&[path]).map_err(open_failed)
    })
    .await
}

/// One page of the history matching the view's search, filters and sort, from the `offset`th video on, with how many
/// match in all. Off the async runtime's threads, since it checks each file on the page still exists.
#[tauri::command]
pub async fn history_page(
    history: State<'_, Arc<History>>,
    query: HistoryQuery,
    offset: u32,
    limit: u32,
) -> Result<HistoryPage, HistoryError> {
    let history = Arc::clone(&history);
    tauri::async_runtime::spawn_blocking(move || history.page(&query, offset, limit))
        .await
        .unwrap_or_else(|error| {
            Err(HistoryError::Database {
                detail: error.to_string(),
            })
        })
}

#[tauri::command]
pub fn history_filters(history: State<'_, Arc<History>>) -> Result<HistoryFilters, HistoryError> {
    history.filters()
}

/// Every download of a video, newest first, for a history row that's expanded.
#[tauri::command]
pub fn video_downloads(
    history: State<'_, Arc<History>>,
    video_id: i64,
) -> Result<Vec<PastDownload>, HistoryError> {
    history.downloads_of(video_id)
}

/// Removes a video from the history and `archive.txt`, so it can be downloaded again. Its files stay.
#[tauri::command]
pub fn forget_video(
    app: AppHandle,
    history: State<'_, Arc<History>>,
    cleaner: State<'_, Arc<tsundoku_core::folder_cleanup::FolderCleaner>>,
    video_id: i64,
) -> Result<(), HistoryError> {
    history.forget(video_id)?;
    crate::browser::notify_url_statuses_changed(&app);
    cleaner.nudge();
    Ok(())
}

/// The IDs of every video the history view's query matches, for ticking them all. Off the async runtime's threads,
/// since Only Missing Files checks each file.
#[tauri::command]
pub async fn history_ids(
    history: State<'_, Arc<History>>,
    query: HistoryQuery,
) -> Result<Vec<i64>, HistoryError> {
    let history = Arc::clone(&history);
    blocking(move || history.ids(&query)).await
}

/// The history view's groups for its query, in order, with how many videos each holds. Off the async runtime's threads,
/// since Only Missing Files checks each file.
#[tauri::command]
pub async fn history_groups(
    history: State<'_, Arc<History>>,
    query: HistoryQuery,
) -> Result<Vec<HistoryGroupCount>, HistoryError> {
    let history = Arc::clone(&history);
    blocking(move || history.groups(&query)).await
}

/// What the files of the videos the history view's query matches take on the disk: every download's files that are
/// still there. Off the async runtime's threads, since it asks the disk about each folder.
#[tauri::command]
pub async fn history_size(
    history: State<'_, Arc<History>>,
    query: HistoryQuery,
) -> Result<HistorySize, HistoryError> {
    let history = Arc::clone(&history);
    blocking(move || history.size(&query)).await
}

/// Per-site and per-folder storage breakdown for videos matching `query` (`TSUN-093`).
#[tauri::command]
pub async fn history_insights(
    history: State<'_, Arc<History>>,
    query: HistoryQuery,
) -> Result<HistoryInsights, HistoryError> {
    let history = Arc::clone(&history);
    blocking(move || history.insights(&query)).await
}

/// What the data folder holds for the history: the database, the kept thumbnails, the downloads' logs and yt-dlp's
/// archive. Off the async runtime's threads, since it lists the thumbnails' folder.
#[tauri::command]
pub async fn history_data_size(
    data_folder: State<'_, DataFolder>,
) -> Result<HistoryData, HistoryError> {
    let paths = DataPaths::new(data_folder.path.clone());
    blocking(move || Ok(paths.history_data())).await
}

/// Forgets several videos at once, as `forget_video` does each, and answers how many were in the history.
#[tauri::command]
pub fn forget_videos(
    app: AppHandle,
    history: State<'_, Arc<History>>,
    cleaner: State<'_, Arc<tsundoku_core::folder_cleanup::FolderCleaner>>,
    video_ids: Vec<i64>,
) -> Result<u32, HistoryError> {
    let count = history.forget_all(&video_ids)?;
    if count > 0 {
        crate::browser::notify_url_statuses_changed(&app);
        cleaner.nudge();
    }
    Ok(count)
}

/// History's Move Files…: moves the videos' files into `folder`, off the async runtime's threads, since a move to
/// another drive copies.
#[tauri::command]
pub async fn move_history_files(
    history: State<'_, Arc<History>>,
    cleaner: State<'_, Arc<tsundoku_core::folder_cleanup::FolderCleaner>>,
    video_ids: Vec<i64>,
    folder: PathBuf,
) -> Result<MovedFiles, HistoryError> {
    let history = Arc::clone(&history);
    let moved = blocking(move || history.move_files(&video_ids, &folder)).await?;
    cleaner.nudge();
    Ok(moved)
}

/// History's Locate Files…: finds the video's missing files in `folder`, where they were moved outside Tsundoku, and
/// records where they are, off the async runtime's threads; how many of its downloads were found.
#[tauri::command]
pub async fn locate_history_files(
    history: State<'_, Arc<History>>,
    video_row: i64,
    folder: PathBuf,
) -> Result<u32, HistoryError> {
    let history = Arc::clone(&history);
    blocking(move || history.locate_files(video_row, &folder)).await
}

/// Renames a History entry's file or dedicated folder on disk and updates its title/paths, then syncs any finished row in Downloads.
#[tauri::command]
pub async fn rename_history_item(
    history: State<'_, Arc<History>>,
    queue: State<'_, Arc<DownloadQueue>>,
    settings: State<'_, Arc<SettingsStore>>,
    cleaner: State<'_, Arc<tsundoku_core::folder_cleanup::FolderCleaner>>,
    video_row: i64,
    name: String,
) -> Result<String, HistoryError> {
    let history = Arc::clone(&history);
    let queue = Arc::clone(&queue);
    let roots = protected_roots(&settings.get());
    let new_primary = blocking(move || {
        let trimmed = name.trim().to_owned();
        let (download_id, new_primary) = history.rename_video(video_row, &trimmed, &roots)?;
        queue.sync_renamed(download_id, &trimmed, &new_primary);
        Ok(new_primary)
    })
    .await?;
    cleaner.nudge();
    Ok(new_primary)
}

fn protected_roots(settings: &Settings) -> Vec<PathBuf> {
    let download_root = settings.downloads.resolved_folder();
    let mut roots = vec![download_root.clone()];
    for rule in &settings.rules.list {
        let folder = rule.folder.trim();
        if folder.is_empty() || folder.contains('{') {
            continue;
        }
        let path = PathBuf::from(folder);
        roots.push(if path.is_absolute() {
            path
        } else {
            download_root.join(path)
        });
    }
    roots
}

/// How many folders hold the videos' files that are still there, to ask before opening many.
#[tauri::command]
pub async fn history_folder_count(
    history: State<'_, Arc<History>>,
    video_ids: Vec<i64>,
) -> Result<u32, HistoryError> {
    let history = Arc::clone(&history);
    blocking(move || {
        let files = history.latest_files(&video_ids)?;
        Ok(folder_count(&files) as u32)
    })
    .await
}

/// Opens each folder holding the videos' files once, with those files selected (only the first when it falls back to
/// File Explorer: `shell::show_in_folders`).
#[tauri::command]
pub async fn show_videos_in_folders(
    history: State<'_, Arc<History>>,
    video_ids: Vec<i64>,
) -> Result<(), HistoryError> {
    let history = Arc::clone(&history);
    blocking(move || {
        let files = history.latest_files(&video_ids)?;
        shell::show_in_folders(&files).map_err(open_failed)
    })
    .await
}

/// Where the history's thumbnails are kept, for the `thumbnail` protocol.
pub struct ThumbnailsFolder(pub PathBuf);

/// Serves a kept thumbnail to the window, at `thumbnail://localhost/<name>` (`http://thumbnail.localhost/<name>` in
/// WebView2), read off the async runtime's threads. Only names `thumbnails::file_name` gives are served, from the
/// thumbnails folder alone, so the window can't read any other file.
pub fn serve_thumbnail<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let folder = context
        .app_handle()
        .try_state::<ThumbnailsFolder>()
        .map(|folder| folder.0.clone());
    let name = request.uri().path().trim_start_matches('/').to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = folder
            .filter(|_| thumbnails::is_file_name(&name))
            .and_then(|folder| fs::read(folder.join(&name)).ok());
        let response = match bytes {
            Some(bytes) => Response::builder()
                .header(header::CONTENT_TYPE, "image/jpeg")
                .header(header::CACHE_CONTROL, "max-age=3600")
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

/// Where creators' pictures are kept, for the `creatorpicture` protocol.
pub struct CreatorPicturesFolder(pub PathBuf);

/// Serves a creator's picture to the window, at `creatorpicture://localhost/<name>`
/// (`http://creatorpicture.localhost/<name>` in WebView2), read off the async runtime's threads. Only names
/// `creator_pictures::file_name` gives are served, from that folder alone. A new picture of a creator gets a new name,
/// so the window may keep one a day.
pub fn serve_creator_picture<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let folder = context
        .app_handle()
        .try_state::<CreatorPicturesFolder>()
        .map(|folder| folder.0.clone());
    let name = request.uri().path().trim_start_matches('/').to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = folder
            .filter(|_| creator_pictures::is_file_name(&name))
            .and_then(|folder| fs::read(folder.join(&name)).ok());
        let response = match bytes {
            Some(bytes) => Response::builder()
                .header(header::CONTENT_TYPE, creator_pictures::content_type(&name))
                .header(header::CACHE_CONTROL, "max-age=86400")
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

/// Serves a Pixiv picture to the window, at `sitepicture://localhost/<its address in base64url>`
/// (`http://sitepicture.localhost/…` in WebView2): Pixiv serves its pictures only with its own Referer, which the
/// window can't send (`site_pictures::fetch`, which asks only Pixiv's picture servers). Fetched off the async runtime's
/// threads, and kept by the window a day.
pub fn serve_site_picture<R: Runtime>(
    _context: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let name = request.uri().path().trim_start_matches('/').to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let response = match site_pictures::fetch(&name) {
            Ok(picture) => Response::builder()
                .header(header::CONTENT_TYPE, picture.content_type)
                .header(header::CACHE_CONTROL, "max-age=86400")
                .body(picture.bytes),
            Err(_) => Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(Vec::new()),
        };
        if let Ok(response) = response {
            responder.respond(response);
        }
    });
}

/// Serves a site's icon to the window, at `siteicon://localhost/<host>` (`http://siteicon.localhost/<host>` in
/// WebView2): the one kept in the data folder, else read from the site (`site_icons::SiteIcons`, which asks only https
/// addresses of a host with a name). Read off the async runtime's threads, and kept by the window a day.
pub fn serve_site_icon<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let icons = context
        .app_handle()
        .try_state::<Arc<SiteIcons>>()
        .map(|icons| Arc::clone(&icons));
    let host = request.uri().path().trim_start_matches('/').to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let response = match icons.map(|icons| icons.icon(&host)) {
            Some(Ok(icon)) => Response::builder()
                .header(header::CONTENT_TYPE, icon.kind.content_type())
                .header(header::CACHE_CONTROL, "max-age=86400")
                .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                .header(header::VARY, "Origin")
                .body(icon.bytes),
            _ => Response::builder()
                .status(StatusCode::NOT_FOUND)
                .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                .header(header::VARY, "Origin")
                .body(Vec::new()),
        };
        if let Ok(response) = response {
            responder.respond(response);
        }
    });
}

/// Serves a cached preview thumbnail to the window, at `previewthumbnail://localhost/<url in base64url>`
/// (`http://previewthumbnail.localhost/<base64url>` in WebView2), reading from `<data>\preview-thumbnails\` when kept
/// or fetching and caching lazily for addresses currently referenced in Pending or Downloads.
pub fn serve_preview_thumbnail<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let previews = context
        .app_handle()
        .try_state::<Arc<PreviewThumbnails>>()
        .map(|previews| Arc::clone(&previews));
    let name = request.uri().path().trim_start_matches('/').to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let response = match previews.map(|previews| previews.get(&name)) {
            Some(Ok(image)) => Response::builder()
                .header(header::CONTENT_TYPE, image.content_type)
                .header(header::CACHE_CONTROL, "max-age=86400")
                .body(image.bytes),
            _ => Response::builder()
                .status(StatusCode::NOT_FOUND)
                .header(header::CACHE_CONTROL, "no-store")
                .body(Vec::new()),
        };
        if let Ok(response) = response {
            responder.respond(response);
        }
    });
}

/// Runs `work` off the async runtime's threads, which must never wait on the disk or Windows' shell.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, HistoryError> + Send + 'static,
) -> Result<T, HistoryError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| {
            Err(HistoryError::Database {
                detail: error.to_string(),
            })
        })
}

fn open_failed(error: std::io::Error) -> HistoryError {
    HistoryError::OpenFailed {
        detail: error.to_string(),
    }
}

#[tauri::command]
pub async fn export_history_links(
    history: State<'_, Arc<History>>,
    query: HistoryQuery,
    ids: Option<Vec<i64>>,
) -> Result<Vec<String>, HistoryError> {
    let history = Arc::clone(&history);
    blocking(move || history.export_links(&query, ids.as_deref())).await
}

#[tauri::command]
pub async fn export_history_file(
    history: State<'_, Arc<History>>,
    query: HistoryQuery,
    ids: Option<Vec<i64>>,
    format: HistoryExportFormat,
    path: String,
) -> Result<u32, HistoryError> {
    let history = Arc::clone(&history);
    blocking(move || history.export_to_file(&query, ids.as_deref(), format, &PathBuf::from(path)))
        .await
}
