//! Settings → About → Debug Log: whether it's written, and opening its latest log (`tsundoku_core::debug_log`).

use std::sync::Arc;

use tauri::State;
use tsundoku_core::debug_log::{self, Area, DebugLog, DebugLogMode, DebugLogStatus};
use tsundoku_core::settings::SettingsStore;

use crate::shell;

#[tauri::command]
pub fn debug_log_status(log: State<'_, Arc<DebugLog>>) -> DebugLogStatus {
    log.status()
}

/// Turns the debug log off, on or to Advanced. Fails when the settings can't be saved, with the reason.
#[tauri::command]
pub fn save_debug_log_mode(
    log: State<'_, Arc<DebugLog>>,
    settings: State<'_, Arc<SettingsStore>>,
    mode: DebugLogMode,
) -> Result<DebugLogStatus, String> {
    log.set_mode(mode, &settings)
        .map_err(|error| error.to_string())
}

/// Saves whether verbose diagnostic tracing is written while debug logging is enabled.
#[tauri::command]
pub fn save_debug_log_verbose(
    log: State<'_, Arc<DebugLog>>,
    settings: State<'_, Arc<SettingsStore>>,
    verbose: bool,
) -> Result<DebugLogStatus, String> {
    log.set_verbose(verbose, &settings)
        .map_err(|error| error.to_string())
}

/// Records a sanitized frontend UI error or slow-IPC trace in the debug log under `Area::Ui`.
#[tauri::command]
pub fn write_ui_debug_log(verbose: bool, message: String) {
    let should_log = if verbose {
        debug_log::verbose()
    } else {
        debug_log::writing()
    };
    if !should_log {
        return;
    }
    let clean = debug_log::sanitize_ui_message(&message);
    if verbose {
        debug_log::write_verbose(Area::Ui, format_args!("{clean}"));
    } else {
        debug_log::write(Area::Ui, format_args!("{clean}"));
    }
}

/// Opens the latest log in the default text editor, off the window's thread. Fails when there's none, or with
/// Windows' reason.
#[tauri::command]
pub async fn open_debug_log(log: State<'_, Arc<DebugLog>>) -> Result<(), String> {
    let latest = log.latest();
    shell::in_background(
        move || {
            let path = latest.ok_or_else(|| "There's no debug log yet.".to_owned())?;
            shell::open_file(&path).map_err(|error| error.to_string())
        },
        |error| error,
    )
    .await
}

/// Shows the latest log in its folder, or opens the folder when there's none.
#[tauri::command]
pub async fn show_debug_log(log: State<'_, Arc<DebugLog>>) -> Result<(), String> {
    let latest = log.latest();
    let folder = log.folder().to_path_buf();
    shell::in_background(
        move || {
            match latest {
                Some(path) => shell::show_in_folders(&[path]),
                None => std::fs::create_dir_all(&folder).and_then(|()| shell::open_folder(&folder)),
            }
            .map_err(|error| error.to_string())
        },
        |error| error,
    )
    .await
}
