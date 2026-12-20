//! Settings → About → Debug Log: whether it's written, opening its latest log, and exporting sanitized logs
//! (`tsundoku_core::debug_log`).

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, State};
use tsundoku_core::bug_report::{self, UserNames};
use tsundoku_core::data_folder;
use tsundoku_core::debug_log::export::write_export_file;
use tsundoku_core::debug_log::{
    self, Area, DebugLog, DebugLogExportFormat, DebugLogExportOptions, DebugLogExportPreview,
    DebugLogMode, DebugLogStatus, DebugLogSummaryContext,
};
use tsundoku_core::settings::{CookiesBrowser, SettingsStore, UpdateChannel};
use tsundoku_core::system;
use tsundoku_core::tools::ToolManager;

use crate::shell;

/// How long cached tool versions stay warm while the user toggles export options.
const TOOL_VERSION_CACHE_TTL: Duration = Duration::from_secs(60);

type CachedToolVersions = (Instant, Vec<(&'static str, Option<String>)>);
static TOOL_VERSIONS_CACHE: OnceLock<Mutex<Option<CachedToolVersions>>> = OnceLock::new();

fn cached_tool_versions(tools: &ToolManager) -> Vec<(&'static str, Option<String>)> {
    let slot = TOOL_VERSIONS_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = slot.lock()
        && let Some((captured_at, versions)) = guard.as_ref()
        && captured_at.elapsed() < TOOL_VERSION_CACHE_TTL
    {
        return versions.clone();
    }
    let fresh = bug_report::tool_versions(&tools.overview());
    if let Ok(mut guard) = slot.lock() {
        *guard = Some((Instant::now(), fresh.clone()));
    }
    fresh
}

fn build_summary_context(app: &AppHandle, include_summary: bool) -> DebugLogSummaryContext {
    let settings = app.state::<Arc<SettingsStore>>().get();
    let log_status = app.state::<Arc<DebugLog>>().status();
    let tools = if include_summary {
        cached_tool_versions(&app.state::<Arc<ToolManager>>())
    } else {
        Vec::new()
    };
    let yt_dlp_channel = match settings.tools.yt_dlp_channel {
        UpdateChannel::Stable => "stable",
        UpdateChannel::Nightly => "nightly",
    }
    .to_owned();
    let cookies_mode = match settings.downloads.cookies_browser {
        Some(CookiesBrowser::Automatic) => "Automatic",
        Some(_) => "Manual",
        None => "None",
    }
    .to_owned();
    let long_paths_enabled = system::long_paths_status(settings.dismissed_long_paths_offer).enabled;

    DebugLogSummaryContext {
        app_version: app.package_info().version.to_string(),
        portable: data_folder::portable_folder().is_some(),
        windows_version: system::windows_version(),
        tools,
        yt_dlp_channel,
        libtorrent_version: tsundoku_libtorrent::version(),
        debug_mode: log_status.mode,
        debug_verbose: log_status.verbose,
        downloads_at_once: settings.downloads.at_once,
        site_at_once: settings.downloads.site_at_once,
        rate_limit: settings.downloads.rate_limit,
        watch_clipboard: settings.adding.watch_clipboard,
        download_right_away: settings.adding.download_right_away,
        browser_take: settings.browser.take,
        torrents_at_once: settings.torrents.downloads_at_once,
        torrent_dht: settings.torrents.dht,
        torrent_require_encryption: settings.torrents.require_encryption,
        torrent_proxy_configured: settings.torrents.proxy.is_some(),
        cookies_mode,
        long_paths_enabled,
    }
}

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

/// Returns the live sanitized debug log preview and full export counts/sizes.
#[tauri::command]
pub async fn preview_debug_log_export(
    app: AppHandle,
    options: DebugLogExportOptions,
) -> Result<DebugLogExportPreview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let log = app.state::<Arc<DebugLog>>();
        let summary = build_summary_context(&app, options.include_summary);
        let user = UserNames::current();
        Ok(log.preview_export(options, &summary, &user))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Returns the complete sanitized debug log export text for clipboard copy.
#[tauri::command]
pub async fn build_debug_log_export(
    app: AppHandle,
    options: DebugLogExportOptions,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let log = app.state::<Arc<DebugLog>>();
        let summary = build_summary_context(&app, options.include_summary);
        let user = UserNames::current();
        Ok(log.build_export(options, &summary, &user))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Writes the sanitized debug log export to `path` as plain `.log` or Deflate `.zip`, returning bytes written.
#[tauri::command]
pub async fn save_debug_log_export(
    app: AppHandle,
    options: DebugLogExportOptions,
    format: DebugLogExportFormat,
    path: PathBuf,
) -> Result<u64, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let log = app.state::<Arc<DebugLog>>();
        let summary = build_summary_context(&app, options.include_summary);
        let user = UserNames::current();
        let content = log.build_export(options, &summary, &user);
        let stem = path
            .file_stem()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .unwrap_or("tsundoku-debug-log");
        let entry_name = format!("{stem}.log");
        write_export_file(&path, &content, format, &entry_name)
            .map_err(|error| error.to_string())?;
        Ok(content.len() as u64)
    })
    .await
    .map_err(|error| error.to_string())?
}
