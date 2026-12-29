//! The torrents' commands: `tsundoku_core`'s torrents exposed to the UI, with their changes sent as an event.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use fuzen_launch::FileAssociationsStatus;
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Emitter, State};
use tsundoku_core::downloads::DownloadError;
use tsundoku_core::pending::files::{self, LinkFileKind};
use tsundoku_core::settings::TorrentOptions;
use tsundoku_core::torrents::handlers::REGISTERED_NAME;
use tsundoku_core::torrents::{
    AddedTorrents, FetchedTorrentLinks, NetworkStatus, Torrent, TorrentDetails, TorrentError,
    TorrentFolderStatus, TorrentListener, TorrentProgress, Torrents,
};

use crate::background;
use crate::queue_status::QueueStatus;
use crate::shell;

/// Sent with every torrent when they change.
const TORRENTS_CHANGED_EVENT: &str = "torrents-changed";
/// Sent every second while torrents download, with each one's `TorrentProgress`.
const TORRENT_PROGRESS_EVENT: &str = "torrent-progress";

/// The header that names a dropped .torrent file for `add_torrent_file`, as `pending::links_in_link_file` takes a
/// file of links' name: a JSON string with every character past ASCII escaped.
const TORRENT_FILE_NAME_HEADER: &str = "tsundoku-file-name";

type TorrentList<'a> = State<'a, Arc<Torrents>>;

/// Passes the torrents' changes on to the UI as events, to the taskbar and the tray (`QueueStatus`, which counts a
/// torrent as a download), and to notifications.
pub struct EventListener {
    pub app: AppHandle,
    pub status: Arc<QueueStatus>,
}

impl TorrentListener for EventListener {
    fn changed(&self, torrents: &[Torrent]) {
        let _ = self.app.emit(TORRENTS_CHANGED_EVENT, torrents);
        self.status.torrents_changed(&self.app, torrents);
        crate::browser::notify_url_statuses_changed(&self.app);
        crate::nudge_folder_cleanup(&self.app);
    }

    fn progress(&self, progress: &[TorrentProgress]) {
        let _ = self.app.emit(TORRENT_PROGRESS_EVENT, progress);
        self.status.torrent_progress(&self.app, progress);
    }

    fn copied_magnet_read(&self, torrent: &Torrent) {
        background::copied_magnet_read(
            &self.app,
            torrent
                .name
                .as_deref()
                .or(torrent.info_hash.as_deref())
                .unwrap_or_default(),
        );
    }
}

#[tauri::command]
pub fn torrents(torrents: TorrentList<'_>) -> Vec<Torrent> {
    torrents.list()
}

/// Adds magnet links pasted, typed or dropped in the window: their file lists are read at once.
#[tauri::command]
pub fn add_torrent_links(
    torrents: TorrentList<'_>,
    links: Vec<String>,
) -> Result<AddedTorrents, DownloadError> {
    torrents.add_magnets(&links)
}

/// Fetches web links to .torrent files pasted, typed or dropped in the window, off the window's thread: those that are
/// torrents are added as dropped .torrent files are, and the others answered, to go on as the web links they are.
#[tauri::command]
pub async fn add_torrent_web_links(
    torrents: TorrentList<'_>,
    links: Vec<String>,
) -> Result<FetchedTorrentLinks, DownloadError> {
    let torrents = Arc::clone(&torrents);
    off_the_window(move || torrents.add_web_links(&links)).await
}

/// Adds a .torrent file dropped on the window: its bytes as the request's body, its name in
/// `TORRENT_FILE_NAME_HEADER`. It's read at once, without the network.
#[tauri::command]
pub fn add_torrent_file(
    torrents: TorrentList<'_>,
    request: Request<'_>,
) -> Result<AddedTorrents, DownloadError> {
    let name = request
        .headers()
        .get(TORRENT_FILE_NAME_HEADER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| serde_json::from_str::<String>(value).ok())
        .unwrap_or_default();
    let bytes = match request.body() {
        InvokeBody::Raw(bytes) => bytes.as_slice(),
        InvokeBody::Json(_) => &[],
    };
    // The UI checked it already (`check_link_file`); a file that isn't a .torrent one, or is too large, isn't read.
    match files::check(&name, bytes.len() as u64) {
        Ok(LinkFileKind::Torrent) => torrents.add_file(&name, bytes),
        _ => Err(DownloadError::WrongState),
    }
}

/// Removes torrents, and answers how many: Undo puts them back (`restore_removed_torrents`). With `delete_files`,
/// what they downloaded is deleted too, and Undo can't; the files are deleted off the window's thread.
#[tauri::command]
pub async fn remove_torrents(
    torrents: TorrentList<'_>,
    ids: Vec<i64>,
    delete_files: bool,
) -> Result<usize, DownloadError> {
    let torrents = Arc::clone(&torrents);
    off_the_window(move || torrents.remove(&ids, delete_files)).await
}

/// Runs what waits for the engine on a thread of its own, off the window's.
pub(crate) async fn off_the_window<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, DownloadError> + Send + 'static,
) -> Result<T, DownloadError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| {
            Err(DownloadError::Unexpected {
                detail: error.to_string(),
            })
        })
}

/// What the details panel shows of a torrent: its files' progress, its peers and its trackers' answers.
#[tauri::command]
pub fn torrent_details(
    torrents: TorrentList<'_>,
    id: i64,
) -> Result<TorrentDetails, DownloadError> {
    torrents.details(id)
}

/// Start, for a torrent ready: it downloads into the folder the rules give it now, in its turn.
#[tauri::command]
pub fn start_torrent(torrents: TorrentList<'_>, id: i64) -> Result<(), DownloadError> {
    torrents.start(id)
}

/// Starts every eligible torrent in `ids`, skipping entries in another state.
#[tauri::command]
pub fn start_torrents(torrents: TorrentList<'_>, ids: Vec<i64>) -> Result<usize, DownloadError> {
    torrents.start_many(&ids)
}

/// Stop, for a torrent downloading or waiting: what it downloaded is kept, with its resume data, which the engine is
/// waited for off the window's thread.
#[tauri::command]
pub async fn stop_torrent(torrents: TorrentList<'_>, id: i64) -> Result<(), DownloadError> {
    let torrents = Arc::clone(&torrents);
    off_the_window(move || torrents.stop(id)).await
}

/// Stops every waiting or running torrent in `ids`, off the window's thread.
#[tauri::command]
pub async fn stop_torrents(
    torrents: TorrentList<'_>,
    ids: Vec<i64>,
) -> Result<usize, DownloadError> {
    let torrents = Arc::clone(&torrents);
    off_the_window(move || torrents.stop_many(&ids)).await
}

/// Resume, for a torrent stopped.
#[tauri::command]
pub fn resume_torrent(torrents: TorrentList<'_>, id: i64) -> Result<(), DownloadError> {
    torrents.resume(id)
}

/// Resumes every stopped torrent in `ids`.
#[tauri::command]
pub fn resume_torrents(torrents: TorrentList<'_>, ids: Vec<i64>) -> Result<usize, DownloadError> {
    torrents.resume_many(&ids)
}

/// Stop Seeding, for a torrent seeding: it's Finished, its resume data kept, which the engine is waited for off the
/// window's thread.
#[tauri::command]
pub async fn stop_seeding(torrents: TorrentList<'_>, id: i64) -> Result<(), DownloadError> {
    let torrents = Arc::clone(&torrents);
    off_the_window(move || torrents.stop_seeding(id)).await
}

/// Stops seeding across every seeding torrent in `ids`, off the window's thread.
#[tauri::command]
pub async fn stop_seeding_torrents(
    torrents: TorrentList<'_>,
    ids: Vec<i64>,
) -> Result<usize, DownloadError> {
    let torrents = Arc::clone(&torrents);
    off_the_window(move || torrents.stop_seeding_many(&ids)).await
}

/// Settings → Torrents: when seeding stops, the speed limits and the engine's network.
#[tauri::command]
pub fn torrent_options(torrents: TorrentList<'_>) -> TorrentOptions {
    torrents.options()
}

/// Saves Settings → Torrents, applied at once to the torrents seeding and the engine's session; answers what was kept.
#[tauri::command]
pub fn save_torrent_options(
    torrents: TorrentList<'_>,
    options: TorrentOptions,
) -> Result<TorrentOptions, DownloadError> {
    torrents.save_options(options)
}

/// What Settings → Torrents says of the engine's network, under its port.
#[tauri::command]
pub fn torrent_network_status(torrents: TorrentList<'_>) -> NetworkStatus {
    torrents.network_status()
}

/// What Settings → Torrents says of the folder .torrent files are taken from: which it is, and whether it's there.
#[tauri::command]
pub fn torrent_folder_status(torrents: TorrentList<'_>) -> TorrentFolderStatus {
    torrents.folder_status()
}

/// Who Windows opens magnet links and .torrent files with, for Settings → Torrents.
#[tauri::command]
pub fn torrent_handlers_status(torrents: TorrentList<'_>) -> FileAssociationsStatus {
    torrents.handlers_status()
}

/// Take Back and Use This Copy: registers this copy again for what's ticked. Fails with Windows' reason.
#[tauri::command]
pub fn reapply_torrent_handlers(torrents: TorrentList<'_>) -> Result<(), String> {
    torrents
        .reapply_handlers()
        .map_err(|error| error.to_string())
}

/// Opens Windows' Default Apps settings at Tsundoku's page, off the window's thread. Fails with Windows' reason.
#[tauri::command]
pub async fn open_default_apps() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        fuzen_launch::open_default_apps_settings(REGISTERED_NAME).map_err(|error| error.to_string())
    })
    .await
    .unwrap_or_else(|error| Err(error.to_string()))
}

/// What Windows opened Tsundoku with when it started (a magnet link clicked, a .torrent file opened), once, for the
/// UI to show: `None` once asked, or when it started otherwise.
#[derive(Default)]
pub struct OpenedAtStart(pub Mutex<Option<AddedTorrents>>);

#[tauri::command]
pub fn opened_at_start(opened: State<'_, OpenedAtStart>) -> Option<AddedTorrents> {
    opened
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
}

/// Resume Seeding, for a finished torrent: it seeds until its target, or until stopped if that's behind it.
#[tauri::command]
pub fn resume_seeding(torrents: TorrentList<'_>, id: i64) -> Result<(), DownloadError> {
    torrents.resume_seeding(id)
}

/// Resumes seeding across every started finished torrent in `ids`.
#[tauri::command]
pub fn resume_seeding_torrents(
    torrents: TorrentList<'_>,
    ids: Vec<i64>,
) -> Result<usize, DownloadError> {
    torrents.resume_seeding_many(&ids)
}

/// Undo for the last removal.
#[tauri::command]
pub fn restore_removed_torrents(torrents: TorrentList<'_>) -> Result<(), DownloadError> {
    torrents.restore_removed().map(|_| ())
}

/// Try Again, for a magnet link whose file list couldn't be read, or a download that stopped on an error.
#[tauri::command]
pub fn try_torrent_again(torrents: TorrentList<'_>, id: i64) -> Result<(), DownloadError> {
    torrents.try_again(id)
}

/// Retries every eligible failed/missing torrent in `ids`.
#[tauri::command]
pub fn try_torrents_again(
    torrents: TorrentList<'_>,
    ids: Vec<i64>,
) -> Result<usize, DownloadError> {
    torrents.try_again_many(&ids)
}

/// Picks which of a torrent's files its download takes, by their place in its list, from 0.
#[tauri::command]
pub fn set_torrent_shared_files(
    torrents: TorrentList<'_>,
    id: i64,
    picked: Vec<u32>,
) -> Result<(), DownloadError> {
    torrents.set_shared_files(id, &picked)
}

/// Picks a torrent's folder, or `None` for the one the rules give. Once started, its files move there, the engine
/// waited for off the window's thread.
#[tauri::command]
pub async fn set_torrent_folder(
    torrents: TorrentList<'_>,
    id: i64,
    folder: Option<String>,
) -> Result<(), DownloadError> {
    let torrents = Arc::clone(&torrents);
    off_the_window(move || torrents.set_folder(id, folder)).await
}

/// Picks a folder across multiple torrents atomically, skipping non-movable entries.
#[tauri::command]
pub async fn set_torrent_folders(
    torrents: TorrentList<'_>,
    ids: Vec<i64>,
    folder: Option<String>,
) -> Result<usize, DownloadError> {
    let torrents = Arc::clone(&torrents);
    off_the_window(move || torrents.set_folders(&ids, folder)).await
}

/// Picks the rule that decides first what it sets for a torrent, by its ID, or `None` for the rules as usual. Once
/// started, its files move to the folder that gives it.
#[tauri::command]
pub async fn set_torrent_rule(
    torrents: TorrentList<'_>,
    id: i64,
    rule_id: Option<String>,
) -> Result<(), DownloadError> {
    let torrents = Arc::clone(&torrents);
    off_the_window(move || torrents.set_rule(id, rule_id)).await
}

/// Picks a rule across multiple torrents atomically, skipping non-movable entries.
#[tauri::command]
pub async fn set_torrent_rules(
    torrents: TorrentList<'_>,
    ids: Vec<i64>,
    rule_id: Option<String>,
) -> Result<usize, DownloadError> {
    let torrents = Arc::clone(&torrents);
    off_the_window(move || torrents.set_rules(&ids, rule_id)).await
}

/// Restart, for a torrent started: what it downloaded is deleted and it downloads again from the start. Returns once
/// its files are deleted.
#[tauri::command]
pub async fn restart_torrent(torrents: TorrentList<'_>, id: i64) -> Result<(), DownloadError> {
    let torrents = Arc::clone(&torrents);
    off_the_window(move || torrents.restart(id)).await
}

/// Locate Files…, for a torrent whose files went missing: the folder they're in now, looked at before it's taken.
#[tauri::command]
pub async fn locate_torrent_files(
    torrents: TorrentList<'_>,
    id: i64,
    folder: String,
) -> Result<(), DownloadError> {
    let torrents = Arc::clone(&torrents);
    off_the_window(move || torrents.locate(id, &folder)).await
}

/// Renames a torrent's single file stem or multi-file folder across all eligible states, off the window's thread.
#[tauri::command]
pub async fn rename_torrent(
    app: AppHandle,
    torrents: TorrentList<'_>,
    id: i64,
    name: String,
    follow_rules: Option<bool>,
) -> Result<(), DownloadError> {
    let torrents = Arc::clone(&torrents);
    off_the_window(move || torrents.rename_following(id, &name, follow_rules.unwrap_or(false)))
        .await?;
    crate::nudge_folder_cleanup(&app);
    Ok(())
}

/// Where renaming a torrent to `name` would move it, for the rename dialog's offer.
#[tauri::command]
pub fn torrent_rename_move(
    torrents: TorrentList<'_>,
    id: i64,
    name: String,
) -> Option<tsundoku_core::rename::RenameMove> {
    torrents.rename_move(id, &name)
}

/// A finished torrent's file to open or show, or `None` when looking for it found its files gone, so the torrent just
/// left Torrents for History, quietly, as the minute's look would have it.
fn found_now(path: Result<PathBuf, DownloadError>) -> Result<Option<PathBuf>, DownloadError> {
    match path {
        Ok(path) => Ok(Some(path)),
        Err(DownloadError::Torrent {
            error: TorrentError::LeftForHistory,
        }) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Opens a completed torrent's primary file in its default app off the window's thread.
#[tauri::command]
pub async fn open_torrent(torrents: TorrentList<'_>, id: i64) -> Result<(), DownloadError> {
    let torrents = Arc::clone(&torrents);
    off_the_window(move || {
        let Some(path) = found_now(torrents.primary_open_target(id))? else {
            return Ok(());
        };
        shell::open_file(&path).map_err(|error| DownloadError::Unexpected {
            detail: error.to_string(),
        })
    })
    .await
}

/// Shows a completed torrent's primary file in its folder off the window's thread.
#[tauri::command]
pub async fn show_torrent_in_folder(
    torrents: TorrentList<'_>,
    id: i64,
) -> Result<(), DownloadError> {
    let torrents = Arc::clone(&torrents);
    off_the_window(move || {
        let Some(path) = found_now(torrents.primary_file_path(id))? else {
            return Ok(());
        };
        shell::show_in_folders(&[path]).map_err(|error| DownloadError::Unexpected {
            detail: error.to_string(),
        })
    })
    .await
}

/// Opens one completed picked file of a torrent by `file_index` in its default app off the window's thread.
#[tauri::command]
pub async fn open_torrent_file(
    torrents: TorrentList<'_>,
    id: i64,
    file_index: u32,
) -> Result<(), DownloadError> {
    let torrents = Arc::clone(&torrents);
    off_the_window(move || {
        let Some(path) = found_now(torrents.file_path_at(id, file_index))? else {
            return Ok(());
        };
        shell::open_file(&path).map_err(|error| DownloadError::Unexpected {
            detail: error.to_string(),
        })
    })
    .await
}

/// Shows one completed picked file of a torrent in its folder off the window's thread.
#[tauri::command]
pub async fn show_torrent_file_in_folder(
    torrents: TorrentList<'_>,
    id: i64,
    file_index: u32,
) -> Result<(), DownloadError> {
    let torrents = Arc::clone(&torrents);
    off_the_window(move || {
        let Some(path) = found_now(torrents.file_path_at(id, file_index))? else {
            return Ok(());
        };
        shell::show_in_folders(&[path]).map_err(|error| DownloadError::Unexpected {
            detail: error.to_string(),
        })
    })
    .await
}
