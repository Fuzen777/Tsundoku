//! Settings → About's and the toast's word on libtorrent's releases (`tsundoku_core::libtorrent_release`), for
//! whoever builds Tsundoku, since only they can bump the pin: a dev build, and a portable copy built on a PC (Fuzen's,
//! from Build-Portable; his choice on 2026-12-10). An installed copy, or one the release workflow built, answers
//! nothing and asks GitHub nothing.

use tauri::{AppHandle, State};
use tsundoku_core::data_folder;
use tsundoku_core::libtorrent_release::{LibtorrentNotice, LibtorrentReleases};
use tsundoku_core::site_limits::now_ms;

use crate::DataFolder;

/// Built by the release workflow on GitHub Actions, which sets `GITHUB_ACTIONS`, rather than on a PC.
const BUILT_BY_RELEASE_WORKFLOW: bool = option_env!("GITHUB_ACTIONS").is_some();

/// Whether this copy looks for libtorrent's releases: a dev build, or a portable copy built on a PC.
fn looks_for_releases() -> bool {
    data_folder::IS_DEV_BUILD
        || (data_folder::portable_folder().is_some() && !BUILT_BY_RELEASE_WORKFLOW)
}

/// The libtorrent this build links and a newer release once one is out, GitHub asked at most once a day; `None` in a
/// copy that doesn't look (`looks_for_releases`).
#[tauri::command]
pub async fn libtorrent_release(
    app: AppHandle,
    data_folder: State<'_, DataFolder>,
) -> Result<Option<LibtorrentNotice>, String> {
    if !looks_for_releases() {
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
