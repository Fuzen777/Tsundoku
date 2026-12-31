//! The Tauri app: the window, the plugins, and the commands that expose `tsundoku_core` to the UI.

mod accounts;
mod appearance;
mod background;
mod backup;
mod bandwidth_service;
mod browser;
mod check_window;
mod click_n_load;
mod debug_logs;
mod downloads;
mod file_preview;
mod file_types;
mod history;
mod libtorrent_release;
mod navigation;
mod notifications;
mod packages;
mod page_files;
mod pause;
mod pending;
mod pixiv_messages;
mod queue_status;
mod report;
mod shell;
mod start_failure;
mod tools;
mod torrent_engine;
mod torrents;
mod watched;
mod web_reader;
mod whats_new;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use fuzen_launch::{Registry, WindowsRegistry};
use tauri::utils::config::AppDirectoriesOverride;
use tauri::{App, AppHandle, Manager, RunEvent, State, WebviewWindow};
use tauri_plugin_fuzen_notifications::FuzenNotificationsExt;
use tauri_plugin_window_state::{AppHandleExt, StateFlags};
use tsundoku_core::app_info::AppInfo;
use tsundoku_core::creator_pictures::{self, CreatorPictures, FfmpegPictureMaker};
use tsundoku_core::data_folder::{self, BuildKind, DataPaths, IS_DEV_BUILD};
use tsundoku_core::database::Database;
use tsundoku_core::debug_log::{self, Area, DebugLog};
use tsundoku_core::downloads::{DownloadQueue, QueueServices, QueueState, ToolRunner};
use tsundoku_core::file_preview::FilePreviewService;
use tsundoku_core::file_types::FileTypeManager;
use tsundoku_core::folder_cleanup::FolderCleaner;
use tsundoku_core::history::History;
use tsundoku_core::packages::PackageStore;
use tsundoku_core::passwords::KnownPasswords;
use tsundoku_core::pending::{PendingLinks, PendingServices};
use tsundoku_core::presets::PresetManager;
use tsundoku_core::preview::{PreviewService, ToolReader};
use tsundoku_core::preview_thumbnails::{self, FfmpegPreviewMaker, PreviewThumbnails};
use tsundoku_core::room::SystemDisks;
use tsundoku_core::rules::RuleManager;
use tsundoku_core::settings::SettingsStore;
use tsundoku_core::site_icons::SiteIcons;
use tsundoku_core::thumbnails::{FfmpegMaker, Thumbnails};
use tsundoku_core::tools::ToolManager;
use tsundoku_core::torrents::handlers::{self, ReadOnlyRegistry};
use tsundoku_core::torrents::{
    FOLDER_LOOK_EVERY, FOLLOW_EVERY, MISSING_LOOK_EVERY, SystemRecycleBin, TorrentServices,
    TorrentState, Torrents, moving::UNFINISHED_FOLDER,
};
use tsundoku_core::watched::{WatchedChoices, WatchedServices, WatchedSources};

/// How long the hidden main window waits for the UI to show it before showing itself, so a UI that fails to start
/// still leaves a window on screen.
const SHOW_WINDOW_FALLBACK_DELAY: Duration = Duration::from_secs(3);

/// Where this build keeps its data, resolved once at startup.
pub(crate) struct DataFolder {
    pub(crate) path: PathBuf,
}

/// Install status and data-location metadata shared between `app_info` and `move_data_location`.
struct DataLocationMeta {
    other_data_folder: PathBuf,
    data_location: fuzen_launch::DataLocationKind,
    install_status: fuzen_launch::InstallStatus,
    can_use_local_data: bool,
}

fn install_status_key(status: fuzen_launch::InstallStatus) -> &'static str {
    match status {
        fuzen_launch::InstallStatus::Installed => "installed",
        fuzen_launch::InstallStatus::Portable => "portable",
        fuzen_launch::InstallStatus::OrphanedInstall => "orphanedInstall",
        fuzen_launch::InstallStatus::Other => "other",
    }
}

fn data_location_key(location: fuzen_launch::DataLocationKind) -> &'static str {
    match location {
        fuzen_launch::DataLocationKind::Local => "local",
        fuzen_launch::DataLocationKind::AppData => "appdata",
    }
}

fn read_initial_update_mode(data_dir: &Path) -> tauri_plugin_fuzen_updater::UpdateMode {
    let parsed = fs::read(data_dir.join("settings.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
    match parsed
        .as_ref()
        .and_then(|value| value.get("updateMode"))
        .and_then(|mode| mode.as_str())
    {
        Some("manual") => tauri_plugin_fuzen_updater::UpdateMode::Manual,
        Some("notify") => tauri_plugin_fuzen_updater::UpdateMode::Notify,
        Some("download") => tauri_plugin_fuzen_updater::UpdateMode::Download,
        Some("auto") => tauri_plugin_fuzen_updater::UpdateMode::Auto,
        _ => tauri_plugin_fuzen_updater::UpdateMode::Notify,
    }
}

fn shutdown_runtime(app: &AppHandle) {
    app.fuzen_clear_notifications();
    if let Some(queue) = app.try_state::<Arc<DownloadQueue>>() {
        queue.shut_down();
    }
    if let Some(torrents) = app.try_state::<Arc<Torrents>>() {
        torrents.shut_down();
    }
    if let Some(cleaner) = app.try_state::<Arc<FolderCleaner>>() {
        cleaner.shut_down();
    }
}

#[tauri::command]
fn reveal_main_window(window: WebviewWindow) {
    let _ = tauri_plugin_fuzen_updater::show_window_on_startup(&window);
}

#[tauri::command]
fn save_update_mode(
    settings: State<'_, Arc<SettingsStore>>,
    mode: tsundoku_core::settings::UpdateMode,
) -> Result<(), String> {
    settings
        .set_update_mode(mode)
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn move_data_location(
    app: AppHandle,
    meta: State<'_, DataLocationMeta>,
    to_local: bool,
) -> Result<(), String> {
    if IS_DEV_BUILD {
        return Err(
            "Every copy of Tsundoku Dev shares one data folder, so it can't be moved.".to_string(),
        );
    }
    let currently_local = meta.data_location == fuzen_launch::DataLocationKind::Local;
    if to_local == currently_local {
        return Ok(());
    }
    if to_local {
        let exe = std::env::current_exe().map_err(|error| error.to_string())?;
        let app_root = exe
            .parent()
            .ok_or_else(|| "Couldn't locate Tsundoku's application folder.".to_string())?;
        if let Err(detail) = fuzen_launch::probe_writable(app_root) {
            return Err(format!("Application folder is not writable: {detail}"));
        }
    }
    let _ = app.save_window_state(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED);
    shutdown_runtime(&app);
    fuzen_launch::restart_to_move(to_local, &[]).map_err(|error| error.to_string())?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn long_paths_status(
    settings: State<'_, Arc<SettingsStore>>,
) -> tsundoku_core::system::LongPathsStatus {
    tsundoku_core::system::long_paths_status(settings.dismissed_long_paths_offer())
}

#[tauri::command]
async fn enable_long_paths() -> tsundoku_core::system::EnableLongPathsOutcome {
    tauri::async_runtime::spawn_blocking(tsundoku_core::system::enable_long_paths)
        .await
        .unwrap_or_else(
            |error| tsundoku_core::system::EnableLongPathsOutcome::Failed {
                detail: error.to_string(),
            },
        )
}

#[tauri::command]
fn dismiss_long_paths_offer(
    settings: State<'_, Arc<SettingsStore>>,
) -> Result<tsundoku_core::system::LongPathsStatus, String> {
    settings
        .set_dismissed_long_paths_offer(true)
        .map_err(|error| error.to_string())?;
    Ok(tsundoku_core::system::long_paths_status(true))
}

#[tauri::command]
fn app_info(
    app: AppHandle,
    data_folder: State<'_, DataFolder>,
    location_meta: State<'_, DataLocationMeta>,
) -> AppInfo {
    let (install_status, can_use_local_data, read_only_reason) = if IS_DEV_BUILD {
        (
            location_meta.install_status,
            location_meta.can_use_local_data,
            Some("Every copy of Tsundoku Dev shares this folder.".to_owned()),
        )
    } else if let Some(app_root) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        && let Some(resolved) = data_folder::resolve_release_location(&app_root)
    {
        let writable = resolved.can_use_local_data;
        let reason = (!writable)
            .then(|| fuzen_launch::probe_writable(&app_root).err())
            .flatten();
        (resolved.install_status, writable, reason)
    } else {
        (
            location_meta.install_status,
            location_meta.can_use_local_data,
            None,
        )
    };
    AppInfo {
        version: app.package_info().version.to_string(),
        is_dev: IS_DEV_BUILD,
        data_folder: data_folder.path.display().to_string(),
        started_in_tray: app
            .try_state::<background::StartedInTray>()
            .is_some_and(|started| started.0),
        portable: data_folder::portable_folder().is_some(),
        install_status: install_status_key(install_status).to_string(),
        data_location: data_location_key(location_meta.data_location).to_string(),
        other_data_folder: location_meta.other_data_folder.display().to_string(),
        can_use_local_data,
        read_only_reason,
    }
}

/// Opens the data folder in the default folder app, else File Explorer, off the window's thread (`shell`). Fails only if
/// Windows can't open it, with its reason.
#[tauri::command]
async fn open_data_folder(data_folder: State<'_, DataFolder>) -> Result<(), String> {
    let folder = data_folder.path.clone();
    shell::in_background(
        move || shell::open_folder(&folder).map_err(|error| error.to_string()),
        |error| error,
    )
    .await
}

/// Opens the download folder (Settings → Downloads, the end of Rules) as `open_data_folder` does, making it first if no
/// download has yet. The core resolves it, so the UI never names a path to open. Fails with Windows' reason.
#[tauri::command]
async fn open_download_folder(queue: State<'_, Arc<DownloadQueue>>) -> Result<(), String> {
    let folder = queue.options().resolved_folder();
    shell::in_background(
        move || {
            fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
            shell::open_folder(&folder).map_err(|error| error.to_string())
        },
        |error| error,
    )
    .await
}

/// Nudges the background empty-folder cleaner (when opted in) after a download, torrent, history, or package change.
pub(crate) fn nudge_folder_cleanup(app: &AppHandle) {
    if let Some(cleaner) = app.try_state::<Arc<FolderCleaner>>() {
        cleaner.nudge();
    }
}

/// Brings the main window to the front: for a second launch of the app, the tray icon, or a click on a notification.
fn focus_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        // Best effort: a window that can't be restored or focused is still the one already open.
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// The window starts hidden (tauri.conf.json) and the UI shows it after its first paint, so it never flashes white.
/// This shows it anyway if the UI hasn't after a few seconds.
fn show_main_window_if_still_hidden(window: WebviewWindow) {
    thread::spawn(move || {
        thread::sleep(SHOW_WINDOW_FALLBACK_DELAY);
        if !window.is_visible().unwrap_or(true) {
            let _ = tauri_plugin_fuzen_updater::show_window_on_startup(&window);
        }
    });
}

/// Opens what lives in the data folder (the settings with the presets and rules, the tools they set up, the history,
/// the download queue and the pending links) and gives each to Tauri's state for the commands. Tsundoku Dev
/// keeps its own data folder (AGENTS.md → Data and Testing).
fn open_data(app: &App) -> Result<Arc<ToolManager>, Box<dyn Error>> {
    let build = if IS_DEV_BUILD {
        BuildKind::Development
    } else {
        BuildKind::Release
    };
    let root = data_folder::resolve(build, app.path().app_local_data_dir()?);
    let paths = DataPaths::new(root.clone());
    fs::create_dir_all(paths.root())?;
    notifications::register(&app.config().identifier, &paths.notification_icon_file());
    app.manage(DataFolder { path: root });
    // Pixiv's sign-in (Settings → Sign-Ins), which gallery-dl's runs read.
    accounts::open(&paths);
    let (accounts_folder, accounts_profile) =
        (paths.accounts_folder(), paths.accounts_browser_folder());

    let startup_started = Instant::now();
    let settings = Arc::new(SettingsStore::open(paths.settings_file())?);
    tsundoku_core::mirrors::prefer_hosts(&settings.get().downloads.preferred_mirror_hosts);
    // Settings → About → Debug Log, which every part of the app writes to while it's on.
    let debug_logs = Arc::new(DebugLog::new(
        paths.debug_logs_folder(),
        settings.get().debug_log,
    ));
    debug_log::start(Arc::clone(&debug_logs));
    app.manage(debug_logs);
    if debug_log::writing() {
        debug_log::write(
            Area::App,
            format_args!(
                "Tsundoku {}{} started on {}",
                app.package_info().version,
                if data_folder::portable_folder().is_some() {
                    " (portable)"
                } else {
                    ""
                },
                tsundoku_core::system::windows_version()
            ),
        );
    }
    let db_started = Instant::now();
    let browser_folder = paths.browser_extension_folder();
    let database = Arc::new(Database::open(&paths.database_file())?);
    let db_elapsed = db_started.elapsed();
    // For Back Up and Restore, which copy the history out of it and back in.
    app.manage(Arc::clone(&database));
    let thumbnails_folder = paths.thumbnails_folder();
    let history = Arc::new(
        History::new(Arc::clone(&database), paths.archive_file())?
            .with_thumbnails_folder(thumbnails_folder.clone()),
    );
    let presets = Arc::new(PresetManager::new(Arc::clone(&settings)));
    let rules = Arc::new(RuleManager::new(Arc::clone(&settings)));
    let file_type_manager = Arc::new(FileTypeManager::new(Arc::clone(&settings)));
    let logs_folder = paths.logs_folder();
    let pictures_folder = paths.pictures_folder();
    let torrents_folder = paths.torrents_folder();
    let creator_pictures_folder = paths.creator_pictures_folder();
    let preview_thumbnails_folder = paths.preview_thumbnails_folder();
    let preview_cache_folder = paths.preview_cache_folder();
    let torrent_accounts_folder = paths.accounts_folder();
    // Sites' icons, for the `siteicon` protocol.
    let site_icons = Arc::new(SiteIcons::new(paths.site_icons_folder()));
    app.manage(Arc::clone(&site_icons));
    let tools_started = Instant::now();
    let tools = Arc::new(ToolManager::new(
        paths,
        Arc::clone(&settings),
        app.package_info().version.to_string(),
    ));
    let tools_elapsed = tools_started.elapsed();
    // The history's thumbnails, made in the background and kept in the data folder.
    Thumbnails::new(
        thumbnails_folder.clone(),
        Arc::clone(&history),
        Arc::new(FfmpegMaker {
            tools: Arc::clone(&tools),
            work_folder: thumbnails_folder.clone(),
            preview_thumbnails_folder: Some(preview_thumbnails_folder.clone()),
        }),
    )
    .start();
    app.manage(history::ThumbnailsFolder(thumbnails_folder));
    // Creators' pictures, kept once per creator for their posts that show none of their own, for the
    // `creatorpicture` protocol.
    let creator_pictures = CreatorPictures::new(
        Arc::clone(&database),
        creator_pictures_folder.clone(),
        Arc::new(FfmpegPictureMaker {
            tools: Arc::clone(&tools),
        }),
    );
    creator_pictures::start(Arc::clone(&creator_pictures));
    // A creator's picture or a site's icon also stays while a rule names it.
    let rules_for_pictures = Arc::clone(&rules);
    creator_pictures.keep_for_rules(Box::new(move || rules_for_pictures.list()));
    creator_pictures.prune_site_icons(site_icons);
    creator_pictures.start();
    app.manage(history::CreatorPicturesFolder(creator_pictures_folder));
    // Preview thumbnails for Pending links, saved Pending listings, and queued downloads, persisted on disk until
    // removed.
    let settings_for_previews = Arc::clone(&settings);
    let preview_thumbnails = PreviewThumbnails::new(
        Arc::clone(&database),
        preview_thumbnails_folder,
        Arc::new(FfmpegPreviewMaker {
            tools: Arc::clone(&tools),
        }),
    )
    .with_pause_check(Arc::new(move || {
        settings_for_previews.get().paused.downloads
    }));
    preview_thumbnails::start(Arc::clone(&preview_thumbnails));
    preview_thumbnails.start();
    app.manage(preview_thumbnails);
    // Everything Tsundoku sends and receives, while Exact Bandwidth is on.
    app.manage(bandwidth_service::BandwidthService::start(
        app.handle().clone(),
    ));
    // The taskbar's progress and the tray's tooltip, from the queue's changes.
    let queue_status = Arc::new(queue_status::QueueStatus::default());
    app.manage(Arc::clone(&queue_status));
    // The torrents count in the same run.
    let torrent_status = Arc::clone(&queue_status);
    let queue_started = Instant::now();
    let queue = DownloadQueue::open(QueueServices {
        database: Arc::clone(&database),
        history: Arc::clone(&history),
        tools: Arc::clone(&tools),
        presets: Arc::clone(&presets),
        settings: Arc::clone(&settings),
        logs_folder,
        runner: Arc::new(ToolRunner),
        listener: Arc::new(downloads::EventListener {
            app: app.handle().clone(),
            status: queue_status,
        }),
        source_choices: Arc::new(WatchedChoices::new(Arc::clone(&database))),
    })?;
    let queue_elapsed = queue_started.elapsed();
    let watched_started = Instant::now();
    let watched_sources = WatchedSources::open(WatchedServices {
        database: Arc::clone(&database),
        history: Arc::clone(&history),
        queue: Arc::clone(&queue),
        presets: Arc::clone(&presets),
        settings: Arc::clone(&settings),
        reader: Arc::new(ToolReader {
            tools: Arc::clone(&tools),
            settings: Arc::clone(&settings),
        }),
        listener: Arc::new(watched::EventListener {
            app: app.handle().clone(),
        }),
        pictures_folder: pictures_folder.clone(),
    });
    watched_sources.start_scheduler(tsundoku_core::watched::schedule::STARTUP_WAKE_SETTLE);
    app.manage(watched::PicturesFolder(pictures_folder));
    let watched_elapsed = watched_started.elapsed();
    let pending_started = Instant::now();
    let pending = PendingLinks::open(PendingServices {
        database: Arc::clone(&database),
        history: Arc::clone(&history),
        queue: Arc::clone(&queue),
        presets: Arc::clone(&presets),
        settings: Arc::clone(&settings),
        reader: Arc::new(ToolReader {
            tools: Arc::clone(&tools),
            settings: Arc::clone(&settings),
        }),
        listener: Arc::new(pending::EventListener {
            app: app.handle().clone(),
        }),
    })?;
    // A creator's picture kept or deleted shows on their links' rows.
    let pending_for_pictures = Arc::downgrade(&pending);
    creator_pictures.on_change(Box::new(move || {
        if let Some(pending) = pending_for_pictures.upgrade() {
            pending.creator_pictures_changed();
        }
    }));
    // The links inside a downloaded Fanbox or Patreon post go to Pending, read as links a page sent.
    let pending_for_posts = Arc::downgrade(&pending);
    tsundoku_core::post_links::on_post_links(Box::new(move |links| {
        if let Some(pending) = pending_for_posts.upgrade() {
            let _ = pending.add_from_page(&links);
        }
    }));
    // Magnet links and .torrent files, each read on its own threads, apart from Pending's links.
    let pending_elapsed = pending_started.elapsed();
    let torrents_started = Instant::now();
    let torrents = Torrents::open(TorrentServices {
        database: Arc::clone(&database),
        settings: Arc::clone(&settings),
        history: Arc::clone(&history),
        engine: Arc::new(torrent_engine::Libtorrent::default()),
        listener: Arc::new(torrents::EventListener {
            app: app.handle().clone(),
            status: torrent_status,
        }),
        metadata_folder: torrents_folder,
        accounts_folder: torrent_accounts_folder,
        disks: Arc::new(SystemDisks),
        follow_every: Some(FOLLOW_EVERY),
        folder_look_every: Some(FOLDER_LOOK_EVERY),
        missing_look_every: Some(MISSING_LOOK_EVERY),
        recycle_bin: Arc::new(SystemRecycleBin),
        registry: if IS_DEV_BUILD {
            Arc::new(ReadOnlyRegistry(WindowsRegistry)) as Arc<dyn Registry>
        } else {
            Arc::new(WindowsRegistry)
        },
        exe: std::env::current_exe()?,
    })?;
    let torrents_elapsed = torrents_started.elapsed();
    // The browser's downloads and torrents: registered as the browser's helper, and listening on its pipe.
    let browser_started = Instant::now();
    browser::start(
        app.handle(),
        browser_folder,
        Arc::clone(&settings),
        Arc::clone(&queue),
        Arc::clone(&pending),
        Arc::clone(&torrents),
        Arc::clone(&history),
    );
    let browser_elapsed = browser_started.elapsed();
    // Links copied in other apps, while Settings → Adding Links has the watcher on: magnet links go to the torrents.
    #[cfg(windows)]
    tsundoku_core::pending::watcher::watch_clipboard(
        tsundoku_core::clipboard::SystemClipboard::new(),
        Arc::downgrade(&pending),
        Arc::downgrade(&torrents),
    );

    // Opt-in empty-folder cleanup inside Tsundoku's chosen download folder (parks when disabled).
    let cleanup_queue = Arc::downgrade(&queue);
    let cleanup_torrents = Arc::downgrade(&torrents);
    let cleanup_settings = Arc::clone(&settings);
    let folder_cleaner = FolderCleaner::new(
        Arc::clone(&settings),
        Arc::new(move || {
            let mut protected = Vec::new();
            if let Some(queue) = cleanup_queue.upgrade() {
                for item in queue.items() {
                    if item.state != QueueState::Done {
                        protected.push(PathBuf::from(item.folder));
                    }
                }
            }
            if let Some(torrents) = cleanup_torrents.upgrade() {
                for torrent in torrents.list() {
                    if torrent.state != TorrentState::Finished {
                        if let Some(folder) = torrent.download_folder {
                            protected.push(PathBuf::from(folder));
                        }
                        if let Some(folder) = torrent.folder {
                            protected.push(PathBuf::from(folder));
                        }
                        if let Some(dest) = torrent.destination {
                            protected.push(PathBuf::from(dest.folder));
                        }
                        if let Some(folder) = torrent.move_to {
                            protected.push(PathBuf::from(folder));
                        }
                        if let Some(folder) = torrent.extracted_to {
                            protected.push(PathBuf::from(folder));
                        }
                    }
                }
            }
            let current = cleanup_settings.get();
            if current.torrents.unfinished.on {
                if let Some(folder) = current.torrents.unfinished.folder.as_deref() {
                    protected.push(PathBuf::from(folder));
                }
                let download_root = current.downloads.resolved_folder();
                protected.push(download_root.join(UNFINISHED_FOLDER));
                protected.push(
                    current
                        .torrents
                        .root
                        .resolved(&download_root)
                        .join(UNFINISHED_FOLDER),
                );
            }
            protected
        }),
    );
    folder_cleaner.start();
    app.manage(folder_cleaner);
    app.manage(Arc::clone(&tools));
    app.manage(Arc::clone(&history));
    app.manage(presets);
    app.manage(rules);
    app.manage(file_type_manager);
    app.manage(Arc::new(tsundoku_core::page_files::PageFinder::default()));
    app.manage(queue);
    app.manage(accounts::SiteSignInSessions::default());
    // Fanbox's API, read from the sign-in window's session.
    accounts::start_fanbox(app.handle(), accounts_profile.clone());
    // Patreon's API, read the same way: Patreon answers it only to a browser.
    web_reader::start_patreon(app.handle(), accounts_profile.clone());
    // Pixiv's warnings, which stop the queue's Pixiv downloads.
    pixiv_messages::start(app.handle(), accounts_folder, accounts_profile);
    app.manage(pending);
    let known_passwords = Arc::new(KnownPasswords::new(
        Arc::clone(&database),
        Arc::clone(&settings),
    ));
    let preview_service = Arc::new(FilePreviewService::new(
        preview_cache_folder,
        Arc::clone(&history),
        Arc::clone(&torrents),
        Arc::clone(&tools),
        known_passwords,
    ));
    app.manage(preview_service);
    app.manage(torrents);
    app.manage(watched_sources);
    app.manage(Arc::new(PreviewService::keeping_listings(Arc::clone(
        &database,
    ))));
    app.manage(Arc::clone(&settings));
    background::start(app.handle(), &settings);
    // Click'n'Load buttons' links, while Settings → Adding Links takes them.
    app.manage(click_n_load::ClickNLoad::default());
    click_n_load::apply(app.handle(), settings.get().adding.click_n_load);
    app.manage(Arc::new(PackageStore::new(
        Arc::clone(&database),
        Arc::clone(&settings),
    )));
    if debug_log::verbose() {
        debug_log::write_verbose(
            Area::App,
            format_args!(
                "Startup phases: db {}, tools {}, queue {}, feeds {}, pending {}, torrents {}, browser {}",
                debug_log::format_elapsed(db_elapsed),
                debug_log::format_elapsed(tools_elapsed),
                debug_log::format_elapsed(queue_elapsed),
                debug_log::format_elapsed(watched_elapsed),
                debug_log::format_elapsed(pending_elapsed),
                debug_log::format_elapsed(torrents_elapsed),
                debug_log::format_elapsed(browser_elapsed),
            ),
        );
    }
    if debug_log::writing() {
        debug_log::write(
            Area::App,
            format_args!(
                "Tsundoku core ready in {}",
                debug_log::format_elapsed(startup_started.elapsed())
            ),
        );
    }
    Ok(tools)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut context = tauri::generate_context!();
    tauri_plugin_fuzen_dev::apply_channel(&mut context, IS_DEV_BUILD);
    if IS_DEV_BUILD {
        // Dev's own link type, whichever configuration it was built with.
        context.config_mut().plugins.0.insert(
            "deep-link".to_owned(),
            serde_json::json!({ "desktop": { "schemes": [tsundoku_core::pending::SEND_SCHEME] } }),
        );
    }
    // The uninstaller's last word: what this exe registered for magnet links, .torrent files and notifications goes,
    // and nothing starts.
    if std::env::args().nth(1).as_deref() == Some(handlers::REMOVE_HANDLERS_ARG) {
        if !IS_DEV_BUILD && let Ok(exe) = std::env::current_exe() {
            let _ = handlers::unregister(&WindowsRegistry, &exe);
        }
        notifications::unregister_installed(&context.config().identifier);
        return;
    }
    if std::env::args().nth(1).as_deref() == Some(bandwidth_service::REMOVE_ARG) {
        bandwidth_service::remove();
        return;
    }
    // Started by a browser as its helper: only passes messages between it and the running app, before anything of
    // Tauri, the window or the single-instance lock.
    #[cfg(windows)]
    if let Some(code) = browser::helper_mode(&context.config().identifier) {
        std::process::exit(code);
    }
    // Drop administrator elevation on launch so drag-and-drop and single-instance handoffs work normally.
    let deelevate_opts = fuzen_launch::DeelevateOptions::new()
        .with_opt_out_flag("--quit-for-publish=")
        .with_opt_out_flag(handlers::REMOVE_HANDLERS_ARG)
        .with_opt_out_flag(bandwidth_service::REMOVE_ARG);
    if matches!(
        fuzen_launch::try_deelevate_current_process(&deelevate_opts),
        fuzen_launch::DeelevateOutcome::Relaunched
    ) {
        std::process::exit(0);
    }

    let args: Vec<String> = std::env::args().collect();
    let is_quit_for_publish = std::env::args()
        .nth(1)
        .is_some_and(|arg| arg.starts_with("--quit-for-publish="));
    if !is_quit_for_publish {
        // When relaunched after an update swap, wait for the exiting copy and capture window restore mode.
        let _startup_args = tauri_plugin_fuzen_updater::handle_startup_args();
    }
    // A failed start says why before the app closes, rather than closing without a word.
    start_failure::watch();

    let (updates_dir, initial_update_mode, location_meta) = if IS_DEV_BUILD {
        let own_dir = fuzen_launch::local_app_data_dir().map_or_else(
            |_| PathBuf::from("data"),
            |dir| dir.join(&context.config().identifier),
        );
        let dev_dir = data_folder::resolve(BuildKind::Development, own_dir);
        let other = data_folder::real_app_data_dir().unwrap_or_else(|| dev_dir.clone());
        let mode = read_initial_update_mode(&dev_dir);
        (
            dev_dir.join("updates"),
            mode,
            DataLocationMeta {
                other_data_folder: other,
                data_location: fuzen_launch::DataLocationKind::AppData,
                install_status: fuzen_launch::InstallStatus::Portable,
                can_use_local_data: false,
            },
        )
    } else {
        let exe = std::env::current_exe().ok();
        let app_root = exe.as_deref().and_then(Path::parent).map(Path::to_path_buf);
        if let (Some(exe_path), Some(root)) = (exe.as_deref(), app_root.as_deref()) {
            if !is_quit_for_publish {
                let _ = fuzen_launch::migrate_legacy_portable_markers(root);
                if let Some(move_req) = fuzen_launch::DataMoveRequest::parse_args(&args)
                    && let Some(app_data) = data_folder::real_app_data_dir()
                    && let Err(error) = fuzen_launch::move_data_for_restart(
                        root,
                        &app_data,
                        move_req,
                        &data_folder::move_data_options(),
                    )
                {
                    start_failure::fail(&format!("Couldn't move Tsundoku's data folder: {error}"));
                }
                let exe_name = exe_path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("Tsundoku.exe");
                tauri_plugin_fuzen_updater::cleanup_stale_files(root, exe_name, &[]);
            }
            if let Some(resolved) = data_folder::resolve_release_location(root) {
                if resolved.data_location == fuzen_launch::DataLocationKind::Local {
                    context.config_mut().app.app_directories_override =
                        Some(AppDirectoriesOverride::Root(resolved.data_dir.clone()));
                    data_folder::set_portable_folder(root.to_path_buf());
                }
                if !is_quit_for_publish {
                    let updates_dir = resolved.data_dir.join("updates");
                    let copy_kind = tauri_plugin_fuzen_updater::detect_copy_kind(root, &[]);
                    let swap_config = tauri_plugin_fuzen_updater::PortableSwapConfig::default();
                    if tauri_plugin_fuzen_updater::apply_staged_on_startup(
                        &updates_dir,
                        exe_path,
                        env!("CARGO_PKG_VERSION"),
                        copy_kind,
                        &swap_config,
                    ) {
                        std::process::exit(0);
                    }
                }
                let mode = read_initial_update_mode(&resolved.data_dir);
                (
                    resolved.data_dir.join("updates"),
                    mode,
                    DataLocationMeta {
                        other_data_folder: resolved.other_data_dir,
                        data_location: resolved.data_location,
                        install_status: resolved.install_status,
                        can_use_local_data: resolved.can_use_local_data,
                    },
                )
            } else {
                let fallback =
                    data_folder::real_app_data_dir().unwrap_or_else(|| root.to_path_buf());
                let mode = read_initial_update_mode(&fallback);
                (
                    fallback.join("updates"),
                    mode,
                    DataLocationMeta {
                        other_data_folder: root.join(data_folder::PORTABLE_DATA_FOLDER),
                        data_location: fuzen_launch::DataLocationKind::AppData,
                        install_status: fuzen_launch::InstallStatus::Installed,
                        can_use_local_data: false,
                    },
                )
            }
        } else {
            let fallback =
                data_folder::real_app_data_dir().unwrap_or_else(|| PathBuf::from("data"));
            let mode = read_initial_update_mode(&fallback);
            (
                fallback.join("updates"),
                mode,
                DataLocationMeta {
                    other_data_folder: fallback.clone(),
                    data_location: fuzen_launch::DataLocationKind::AppData,
                    install_status: fuzen_launch::InstallStatus::Installed,
                    can_use_local_data: false,
                },
            )
        }
    };

    notifications::set_process_aumid(&context.config().identifier);
    let app_handle_slot: Arc<Mutex<Option<AppHandle>>> = Arc::new(Mutex::new(None));
    let busy_slot = Arc::clone(&app_handle_slot);
    let exit_slot = Arc::clone(&app_handle_slot);
    let setup_slot = Arc::clone(&app_handle_slot);

    let mut builder = tauri::Builder::default()
        .manage(location_meta)
        // First, as the plugin requires: a second launch focuses the running window instead of opening another copy,
        // so two copies never share the data folder. A launch for a page a browser sent hands it to the deep link
        // plugin instead (background::start), leaving the browser in front.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if let Some(request) = args
                .get(1)
                .filter(|arg| arg.starts_with("--quit-for-publish="))
            {
                if request == &format!("--quit-for-publish={}", std::process::id()) {
                    background::quit(app);
                }
            } else if args.iter().any(|arg| arg == fuzen_launch::MOVE_DATA_FLAG) {
                // Handled by the fresh copy after exit.
            } else if args.iter().any(|arg| arg == background::IN_TRAY_ARG) {
                // Started for the tray (at sign-in, or by the browser's helper) while already running: it stays as it
                // is.
            } else if let Some(opened) = handlers::opened_in(&args) {
                // A magnet link clicked or a .torrent file opened, which Windows opened with Tsundoku.
                background::open_with_tsundoku(app, opened);
            } else if !background::is_sent_link(&args) {
                focus_main_window(app);
            }
        }))
        // tsundoku://add?url=… links, which the browser bookmark in Settings → Adding Links opens.
        .plugin(tauri_plugin_deep_link::init())
        // Visibility is left out: the window stays hidden until the UI has painted.
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .with_denylist(&[tauri_plugin_fuzen_notifications::OVERLAY_LABEL])
                .build(),
        )
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            match event {
                tauri::WindowEvent::Destroyed => {
                    window.app_handle().fuzen_clear_notifications();
                }
                tauri::WindowEvent::ThemeChanged(new_theme) => {
                    let handle = window.app_handle();
                    if let (Some(settings), Some(browser)) = (
                        handle.try_state::<Arc<SettingsStore>>(),
                        handle.try_state::<browser::Browser>(),
                    ) {
                        let saved_appearance = settings.get().appearance;
                        if saved_appearance.theme == tsundoku_core::settings::Theme::Auto {
                            browser.appearance_changed(
                                &saved_appearance,
                                Some(appearance::resolved_from_tauri_theme(*new_theme)),
                            );
                        }
                    }
                }
                _ => {}
            }
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        // Restarts the app after a backup restore.
        .plugin(tauri_plugin_process::init())
        // Start with Windows: an entry among Windows' startup apps, which starts Tsundoku in the tray.
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .app_name(background::startup_name())
                .args([background::IN_TRAY_ARG])
                .build(),
        )
        // The clipboard shortcut, registered once the settings are read (background::start).
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(background::on_shortcut)
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        // Windows' Snap Layouts over the title bar's Maximize, which `@fuzen/ui` draws.
        .plugin(tauri_plugin_fuzen_title_bar::init())
        // Mica, Mica Alt or Acrylic behind the window, which the UI changes with `setBackdrop`.
        .plugin(tauri_plugin_fuzen_backdrop::init())
        // Shared desktop notification overlay, coordinated across Fuzen apps.
        .plugin(
            tauri_plugin_fuzen_notifications::Builder::new()
                .app_identity(background::app_identity())
                .build(),
        )
        .register_asynchronous_uri_scheme_protocol("thumbnail", history::serve_thumbnail)
        .register_asynchronous_uri_scheme_protocol("picture", watched::serve_picture)
        .register_asynchronous_uri_scheme_protocol("sitepicture", history::serve_site_picture)
        .register_asynchronous_uri_scheme_protocol("siteicon", history::serve_site_icon)
        .register_asynchronous_uri_scheme_protocol("creatorpicture", history::serve_creator_picture)
        .register_asynchronous_uri_scheme_protocol(
            "previewthumbnail",
            history::serve_preview_thumbnail,
        )
        .register_asynchronous_uri_scheme_protocol("preview", file_preview::serve_preview)
        .register_asynchronous_uri_scheme_protocol("clippreview", file_preview::serve_clip_preview);
    if IS_DEV_BUILD {
        builder = builder.plugin(tauri_plugin_fuzen_dev::init());
    }
    let updater_plugin = tauri_plugin_fuzen_updater::Builder::new()
        .dev_build(IS_DEV_BUILD)
        .updates_dir(updates_dir)
        .initial_mode(initial_update_mode)
        .is_busy(move || {
            let Ok(guard) = busy_slot.lock() else {
                return false;
            };
            let Some(app) = guard.as_ref() else {
                return false;
            };
            let downloads_active = app
                .try_state::<Arc<DownloadQueue>>()
                .is_some_and(|queue| queue.running_count() > 0);
            let torrents_active = app
                .try_state::<Arc<Torrents>>()
                .is_some_and(|torrents| torrents.running_count() > 0);
            let tools_active = app
                .try_state::<Arc<ToolManager>>()
                .is_some_and(|tools| tools.is_working());
            downloads_active || torrents_active || tools_active
        })
        .on_before_exit(move || {
            if let Ok(guard) = exit_slot.lock()
                && let Some(app) = guard.as_ref()
            {
                let _ = app.save_window_state(
                    StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED,
                );
                shutdown_runtime(app);
            }
        });
    let builder = updater_plugin.register(builder);
    builder
        .setup(move |app| {
            // A publish request can race with the original process exiting.
            if std::env::args()
                .nth(1)
                .is_some_and(|arg| arg.starts_with("--quit-for-publish="))
            {
                app.handle().exit(0);
                return Ok(());
            }
            if let Ok(mut guard) = setup_slot.lock() {
                *guard = Some(app.handle().clone());
            }
            let window = app
                .get_webview_window("main")
                .expect("tauri.conf.json defines the main window");

            let tool_manager =
                open_data(app).unwrap_or_else(|error| start_failure::fail(&error.to_string()));
            background::sync_notification_config(
                app.handle(),
                &app.state::<Arc<SettingsStore>>().get().adding,
            );
            app.manage(check_window::CheckWindow::default());
            check_window::open_from_environment(app.handle());
            whats_new::note_start(
                app.handle(),
                &app.state::<Arc<SettingsStore>>(),
                tool_manager.needs_setup(),
            );
            tools::start_daily_updates(app.handle().clone(), tool_manager);
            // The saved theme and backdrop, while the window is still hidden, so its title bar, DWM backdrop and the
            // WebView match from the first frame. A window left in Windows' theme is still usable, so a failure doesn't
            // stop the app.
            let saved_appearance = app.state::<Arc<SettingsStore>>().get().appearance;
            let _ = appearance::apply_theme(&window, saved_appearance.theme);
            if let Some(browser) = app.try_state::<browser::Browser>() {
                browser.appearance_changed(
                    &saved_appearance,
                    appearance::resolve_theme(app.handle(), saved_appearance.theme),
                );
            }
            appearance::show_saved_backdrop(&window, &saved_appearance);

            // Started by Windows with the tray on, the window waits there until it's opened.
            if !app.state::<background::StartedInTray>().0 {
                show_main_window_if_still_hidden(window);
            }
            start_failure::started();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            accounts::pixiv_account,
            accounts::sign_in_to_pixiv,
            accounts::sign_out_of_pixiv,
            accounts::fanbox_sign_in,
            accounts::sign_in_to_fanbox,
            accounts::sign_out_of_fanbox,
            accounts::site_sign_ins,
            accounts::active_site_sign_in,
            accounts::start_site_sign_in,
            accounts::navigate_site_sign_in,
            accounts::focus_site_sign_in,
            accounts::finish_site_sign_in,
            accounts::cancel_site_sign_in,
            accounts::import_site_cookies,
            accounts::rename_site_sign_in,
            accounts::remove_site_sign_in,
            pixiv_messages::pixiv_warning_status,
            pixiv_messages::check_pixiv_messages,
            pixiv_messages::dismiss_pixiv_warning,
            app_info,
            open_data_folder,
            open_download_folder,
            browser::browser_status,
            browser::repair_browser_connection,
            browser::clear_browser_seen,
            browser::set_browser_options,
            browser::browser_seen,
            browser::show_browser_extension,
            browser::open_browser,
            debug_logs::debug_log_status,
            debug_logs::save_debug_log_mode,
            debug_logs::save_debug_log_verbose,
            debug_logs::write_ui_debug_log,
            debug_logs::open_debug_log,
            debug_logs::show_debug_log,
            debug_logs::preview_debug_log_export,
            debug_logs::build_debug_log_export,
            debug_logs::save_debug_log_export,
            backup::save_backup,
            backup::restore_backup,
            click_n_load::click_n_load_status,
            tools::tools_need_setup,
            tools::first_run_options,
            tools::save_first_run_choices,
            tools::set_tool_caches,
            tools::tools_overview,
            tools::detect_tools,
            tools::tool_downloads,
            tools::install_tool,
            tools::use_tool_copy,
            tools::cancel_tool_operation,
            tools::update_yt_dlp,
            tools::update_gallery_dl,
            tools::check_tool_update,
            tools::update_all_tools,
            tools::set_yt_dlp_channel,
            tools::supported_sites,
            history::fetch_preview,
            history::open_pending_listing,
            history::refresh_pending_listing,
            history::attach_pending_listing,
            history::save_pending_listing_ticks,
            history::skip_listing_items,
            history::cancel_preview,
            history::video_formats,
            history::cancel_video_formats,
            history::load_more_of_listing,
            history::cancel_loading_more,
            history::count_listing,
            history::left_out_files,
            history::left_out_shared_files,
            history::inspect_remote_zip,
            history::listing_kind,
            history::open_download,
            history::show_download_in_folder,
            history::history_page,
            history::history_filters,
            history::video_downloads,
            history::forget_video,
            history::history_ids,
            history::history_groups,
            history::history_size,
            history::history_insights,
            history::history_data_size,
            history::forget_videos,
            history::move_history_files,
            history::locate_history_files,
            history::rename_history_item,
            history::history_folder_count,
            history::show_videos_in_folders,
            history::download_files,
            history::open_download_file,
            history::show_download_file_in_folder,
            file_preview::inspect_file_preview,
            file_preview::inspect_archive_entry_preview,
            file_preview::prepare_media_preview,
            file_preview::cancel_file_preview,
            file_preview::read_epub_chapter,
            file_preview::download_preview_images,
            file_preview::fetch_fanbox_post_images,
            downloads::presets_overview,
            downloads::save_preset,
            downloads::duplicate_preset,
            downloads::delete_preset,
            downloads::add_preset,
            downloads::create_custom_preset,
            downloads::move_preset,
            downloads::reset_preset,
            downloads::set_default_preset,
            downloads::preset_arguments,
            downloads::folder_rules,
            downloads::save_folder_rules,
            downloads::skip_rules,
            downloads::save_skip_rules,
            downloads::rule_skip_clipboard,
            file_types::file_types,
            file_types::save_file_types,
            file_types::reset_file_types,
            downloads::download_destination,
            downloads::download_destinations,
            downloads::rule_preset,
            downloads::rule_presets,
            downloads::rule_download_right_away,
            downloads::rule_take_browser,
            downloads::rule_unpacking,
            downloads::rule_inspect_remote_zip,
            downloads::rule_trial,
            downloads::rule_suggestions,
            downloads::rule_examples,
            downloads::explain_rule_match,
            downloads::queue_items,
            downloads::add_to_queue,
            downloads::add_post_to_queue,
            downloads::set_queue_folder,
            downloads::add_many_to_queue,
            downloads::default_download_folder,
            downloads::stop_download,
            downloads::resume_download,
            downloads::retry_download,
            downloads::switch_queue_mirror,
            downloads::try_next_queue_mirror,
            downloads::relink_download,
            downloads::try_download_now,
            downloads::enter_download_password,
            downloads::enter_archive_password,
            downloads::past_password_count,
            downloads::forget_past_passwords,
            check_window::open_check_window,
            downloads::cancel_download,
            downloads::stop_all_downloads,
            downloads::resume_all_downloads,
            downloads::retry_failed_downloads,
            downloads::stop_these_downloads,
            downloads::resume_these_downloads,
            downloads::retry_these_downloads,
            downloads::cancel_these_downloads,
            downloads::clear_these_downloads,
            downloads::download_next,
            downloads::clear_finished_downloads,
            downloads::remove_finished_download,
            downloads::restore_cleared_downloads,
            downloads::rename_queue_item,
            downloads::queue_rename_move,
            packages::packages_overview,
            packages::create_package,
            packages::edit_package,
            packages::dissolve_package,
            packages::set_pending_packages,
            packages::set_queue_packages,
            packages::open_package_folder,
            downloads::open_download_log,
            downloads::download_log,
            report::download_details,
            whats_new::whats_new,
            whats_new::dismiss_whats_new,
            whats_new::release_notes,
            whats_new::save_whats_new_options,
            libtorrent_release::libtorrent_release,
            downloads::list_arrangements,
            downloads::save_list_arrangements,
            downloads::picker_layouts,
            downloads::save_picker_layouts,
            downloads::folded_headers,
            downloads::save_folded_headers,
            navigation::navigation_options,
            navigation::save_navigation_options,
            navigation::save_visited_view,
            pending::pending_links,
            watched::watched_sources,
            watched::add_watched_source,
            watched::edit_watched_source,
            watched::set_watched_schedule_override,
            watched::set_watched_cookie_source,
            watched::preview_watched_folder,
            watched::watched_options,
            watched::save_watched_options,
            watched::remove_watched_source,
            watched::watched_picture_choices,
            watched::pick_watched_picture,
            watched::crop_watched_picture,
            watched::reset_watched_picture,
            watched::check_watched_source,
            watched::check_watched_sources,
            watched::set_watched_source_disabled,
            watched::wake_watched_source,
            watched::set_watched_source_pinned,
            watched::set_watched_site_disabled,
            watched::download_watched_items,
            watched::download_new_watched_items,
            watched::download_locked_watched_items,
            watched::skip_watched_items,
            watched::skip_new_watched_items,
            watched::skip_locked_watched_items,
            watched::skip_locked_all_watched_items,
            watched::save_watched_ticks,
            pending::links_in_text,
            pending::links_in_copy,
            pending::check_link_file,
            pending::links_in_link_file,
            pending::links_in_file_at,
            pending::clipboard_text,
            pending::add_pending_links,
            pending::add_pending_links_from_files,
            pending::remove_pending_links,
            pending::restore_removed_pending_links,
            pending::read_pending_link_again,
            pending::switch_pending_mirror,
            pending::try_next_pending_mirror,
            pending::unlock_pending_link,
            pending::add_link_to_pick,
            pending::pending_link_picked,
            pending::set_pending_preset,
            pending::set_pending_folder,
            pending::set_pending_rule,
            pending::set_pending_presets,
            pending::set_pending_cookie_source,
            pending::set_pending_folders,
            pending::set_pending_rules,
            pending::rename_pending_link,
            pending::prefetch_pending_links,
            pending::cancel_pending_prefetch,
            pending::load_more_pending_listing,
            pending::cancel_pending_load_more,
            pending::pending_load_more_status,
            pending::set_pending_post_files,
            pending::set_pending_shared_files,
            pending::inspect_pending_remote_zip,
            pending::start_pending_links,
            pending::start_pending_link_with_quality,
            pending::removed_links_count,
            pending::clear_removed_links,
            pending::adding_options,
            pending::save_adding_options,
            torrents::torrents,
            torrents::add_torrent_links,
            torrents::add_torrent_web_links,
            torrents::add_torrent_file,
            torrents::remove_torrents,
            torrents::restore_removed_torrents,
            torrents::try_torrent_again,
            torrents::try_torrents_again,
            torrents::set_torrent_shared_files,
            torrents::set_torrent_folder,
            torrents::set_torrent_folders,
            torrents::set_torrent_rule,
            torrents::set_torrent_rules,
            torrents::restart_torrent,
            torrents::locate_torrent_files,
            torrents::rename_torrent,
            torrents::torrent_rename_move,
            torrents::open_torrent,
            torrents::show_torrent_in_folder,
            torrents::open_torrent_file,
            torrents::show_torrent_file_in_folder,
            torrents::start_torrent,
            torrents::start_torrents,
            torrents::torrent_details,
            torrents::stop_torrent,
            torrents::stop_torrents,
            torrents::resume_torrent,
            torrents::resume_torrents,
            torrents::stop_seeding,
            torrents::stop_seeding_torrents,
            torrents::resume_seeding,
            torrents::resume_seeding_torrents,
            torrents::torrent_options,
            torrents::save_torrent_options,
            torrents::torrent_network_status,
            torrents::torrent_folder_status,
            torrents::torrent_handlers_status,
            page_files::look_for_page_files,
            page_files::add_page_files,
            torrents::open_default_apps,
            torrents::reapply_torrent_handlers,
            torrents::opened_at_start,
            background::background_options,
            background::save_background_options,
            pause::paused,
            pause::set_paused,
            pause::toggle_paused,
            pause::toggle_transfers_paused,
            appearance::appearance_options,
            appearance::save_appearance_options,
            downloads::download_options,
            downloads::save_download_options,
            downloads::mirror_hosts,
            downloads::browser_cookie_sources,
            downloads::rule_cookies_from,
            background::send_test_notification,
            history::export_history_links,
            history::export_history_file,
            long_paths_status,
            enable_long_paths,
            dismiss_long_paths_offer,
            bandwidth_service::exact_bandwidth_status,
            bandwidth_service::set_exact_bandwidth,
            bandwidth_service::dismiss_exact_bandwidth_offer,
            reveal_main_window,
            save_update_mode,
            move_data_location,
        ])
        .build(context)
        .expect("error while building tauri application")
        .run(|app, event| {
            // Stop active downloads cleanly and end the torrent session cleanly so paused progress and partial files persist.
            if let RunEvent::Exit = event {
                shutdown_runtime(app);
            }
        });
}

#[cfg(test)]
mod tests {
    #[test]
    fn windows_manifest_declares_common_controls_and_long_path_aware() {
        let manifest = include_str!("../windows/app.manifest");
        assert!(manifest.contains("Microsoft.Windows.Common-Controls"));
        assert!(manifest.contains(
            r#"<longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>"#
        ));
    }
}
