//! Settings → About's and the toast's word on libtorrent's releases (`tsundoku_core::libtorrent_release`), in dev builds
//! only: a release build answers nothing and asks GitHub nothing, since only whoever builds Tsundoku can bump the pin.

use tauri::{AppHandle, State};
use tsundoku_core::libtorrent_release::{LibtorrentNotice, LibtorrentReleases};
use tsundoku_core::site_limits::now_ms;

use crate::DataFolder;

/// The libtorrent this build links and a newer release once one is out, GitHub asked at most once a day; `None` in a
/// release build.
#[tauri::command]
pub async fn libtorrent_release(
    app: AppHandle,
    data_folder: State<'_, DataFolder>,
) -> Result<Option<LibtorrentNotice>, String> {
    if !cfg!(debug_assertions) {
        return Ok(None);
    }
    let releases =
        LibtorrentReleases::new(&data_folder.path, &app.package_info().version.to_string());
    tauri::async_runtime::spawn_blocking(move || {
        Some(releases.notice(&tsundoku_libtorrent::version(), now_ms()))
    })
    .await
    .map_err(|error| error.to_string())
}
