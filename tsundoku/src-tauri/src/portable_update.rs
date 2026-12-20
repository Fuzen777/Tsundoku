//! Tauri commands exposing portable self-updating (`tsundoku_core::portable_update`) to the UI.

use tauri::{AppHandle, Emitter};
use tsundoku_core::data_folder;
use tsundoku_core::portable_update::{
    self, EXE_NAME, PORTABLE_MANIFEST_URL, PortableUpdateInfo, PortableUpdateProgress,
    WAIT_FOR_PID_ARG_PREFIX,
};

/// Emitted while downloading a signed portable release ZIP.
const PORTABLE_UPDATE_PROGRESS_EVENT: &str = "portable-update-progress";

fn updater_pubkey(app: &AppHandle) -> Result<String, String> {
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|value| value.get("pubkey"))
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "Updater public key is missing from tauri.conf.json.".to_owned())
}

/// Checks `portable-latest.json` on GitHub Releases for a newer portable version.
#[tauri::command]
pub async fn check_portable_update(app: AppHandle) -> Result<Option<PortableUpdateInfo>, String> {
    if data_folder::portable_folder().is_none() {
        return Ok(None);
    }
    let current_version = app.package_info().version.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        portable_update::check_manifest(PORTABLE_MANIFEST_URL, &current_version)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Downloads, verifies (Minisign + signed version), stages, swaps `Tsundoku.exe`, relaunches with `--wait-for-pid`,
/// and exits cleanly so the new process waits for the single-instance lock to release before starting.
#[tauri::command]
pub async fn install_portable_update(
    app: AppHandle,
    update: PortableUpdateInfo,
) -> Result<(), String> {
    let Some(portable_folder) = data_folder::portable_folder().map(|path| path.to_path_buf())
    else {
        return Err(portable_update::PortableUpdateError::NotPortable.to_string());
    };
    let pubkey = updater_pubkey(&app)?;
    let current_exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let exe_name = current_exe
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(EXE_NAME)
        .to_owned();

    let progress_app = app.clone();
    let staged_exe = tauri::async_runtime::spawn_blocking(move || {
        portable_update::download_and_stage_update(
            &update,
            &pubkey,
            &portable_folder,
            &exe_name,
            |received, total| {
                let _ = progress_app.emit(
                    PORTABLE_UPDATE_PROGRESS_EVENT,
                    PortableUpdateProgress { received, total },
                );
            },
        )
        .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())??;

    let old_exe = portable_update::swap_executable(&current_exe, &staged_exe)
        .map_err(|error| error.to_string())?;

    let wait_arg = format!("{WAIT_FOR_PID_ARG_PREFIX}{}", std::process::id());
    if let Err(error) = std::process::Command::new(&current_exe)
        .arg(wait_arg)
        .spawn()
    {
        let _ = portable_update::rollback_swap(&current_exe, &old_exe);
        return Err(format!(
            "Couldn't relaunch Tsundoku after updating: {error}"
        ));
    }

    app.exit(0);
    Ok(())
}
