//! JDownloader-style named download packages exposed to the UI over Tauri commands and events.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use tauri::{AppHandle, Emitter, State};
use tsundoku_core::downloads::{DownloadError, DownloadQueue};
use tsundoku_core::packages::{
    Package, PackageEditSummary, PackageError, PackageStore, PackagesOverview,
};
use tsundoku_core::pending::PendingLinks;

use crate::shell;

/// Sent with `PackagesOverview` whenever active or recent packages change.
pub const PACKAGES_CHANGED_EVENT: &str = "packages-changed";

type Packages<'a> = State<'a, Arc<PackageStore>>;
type Pending<'a> = State<'a, Arc<PendingLinks>>;
type Queue<'a> = State<'a, Arc<DownloadQueue>>;

pub fn emit_packages(app: &AppHandle, packages: &PackageStore) {
    if let Ok(overview) = packages.overview() {
        let _ = app.emit(PACKAGES_CHANGED_EVENT, overview);
    }
}

#[tauri::command]
pub fn packages_overview(packages: Packages<'_>) -> Result<PackagesOverview, PackageError> {
    packages.overview()
}

#[tauri::command]
pub fn create_package(
    app: AppHandle,
    packages: Packages<'_>,
    name: String,
    base_folder: String,
    subfolder_by_name: bool,
    resurrect_id: Option<i64>,
) -> Result<Package, PackageError> {
    let package =
        packages.create_or_resurrect(&name, &base_folder, subfolder_by_name, resurrect_id)?;
    emit_packages(&app, &packages);
    Ok(package)
}

#[tauri::command]
#[expect(
    clippy::too_many_arguments,
    reason = "Tauri command parameters map directly to PackageDialog form fields"
)]
pub async fn edit_package(
    app: AppHandle,
    packages: Packages<'_>,
    pending: Pending<'_>,
    queue: Queue<'_>,
    cleaner: State<'_, Arc<tsundoku_core::folder_cleanup::FolderCleaner>>,
    id: i64,
    name: String,
    base_folder: String,
    subfolder_by_name: bool,
    move_done_files: bool,
) -> Result<PackageEditSummary, DownloadError> {
    let packages = Arc::clone(&packages);
    let pending = Arc::clone(&pending);
    let queue = Arc::clone(&queue);
    let summary = tauri::async_runtime::spawn_blocking(move || {
        let (updated, folder_changed) =
            packages.update(id, &name, &base_folder, subfolder_by_name)?;
        let updated_pending = pending.package_updated(id);
        let summary = queue.apply_package_update(
            &updated,
            folder_changed,
            move_done_files,
            updated_pending,
        )?;
        emit_packages(&app, &packages);
        Ok::<_, DownloadError>(summary)
    })
    .await
    .map_err(|error| DownloadError::Unexpected {
        detail: error.to_string(),
    })??;
    if summary.moved_done > 0 {
        cleaner.nudge();
    }
    Ok(summary)
}

#[tauri::command]
pub fn dissolve_package(
    app: AppHandle,
    packages: Packages<'_>,
    pending: Pending<'_>,
    queue: Queue<'_>,
    id: i64,
) -> Result<(), DownloadError> {
    let _ = pending.dissolve_package(id)?;
    let _ = queue.dissolve_package(id)?;
    emit_packages(&app, &packages);
    Ok(())
}

#[tauri::command]
pub fn set_pending_packages(
    app: AppHandle,
    packages: Packages<'_>,
    pending: Pending<'_>,
    ids: Vec<i64>,
    package_id: Option<i64>,
) -> Result<usize, DownloadError> {
    let updated = pending.set_packages(&ids, package_id)?;
    emit_packages(&app, &packages);
    Ok(updated)
}

#[tauri::command]
pub fn set_queue_packages(
    app: AppHandle,
    packages: Packages<'_>,
    queue: Queue<'_>,
    ids: Vec<i64>,
    package_id: Option<i64>,
) -> Result<usize, DownloadError> {
    let updated = queue.set_packages(&ids, package_id)?;
    emit_packages(&app, &packages);
    Ok(updated)
}

#[tauri::command]
pub async fn open_package_folder(packages: Packages<'_>, id: i64) -> Result<(), DownloadError> {
    let package = packages.get(id)?.ok_or(PackageError::NotFound)?;
    let folder = PathBuf::from(&package.folder);
    let failed = |detail: String| DownloadError::Unexpected { detail };
    shell::in_background(
        move || {
            fs::create_dir_all(&folder).map_err(|error| DownloadError::Folder {
                path: folder.display().to_string(),
                detail: error.to_string(),
            })?;
            shell::open_folder(&folder).map_err(|error| DownloadError::Folder {
                path: folder.display().to_string(),
                detail: error.to_string(),
            })
        },
        failed,
    )
    .await
}
