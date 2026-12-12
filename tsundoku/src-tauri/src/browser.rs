//! The browser's downloads (Settings → Browser): `tsundoku_core::browser` exposed to the UI. At each start the app
//! registers itself as the browser's helper and listens on its pipe; started by a browser as that helper, the exe only
//! passes messages on (`helper_mode`), before anything of Tauri runs.

use std::path::PathBuf;
use std::sync::{Arc, Weak};

use tauri::{AppHandle, Emitter, Manager, State};
use tsundoku_core::browser::{
    Bridge, BridgeListener, BrowserStatus, HelperRegistration, SeenDownload, ShippedExtension,
    TakeSink, extension, host_name,
};
use tsundoku_core::downloads::{AdoptedDirect, BrowserCookies, DownloadQueue, TakenDirect};
use tsundoku_core::settings::{BrowserSettings, SettingsStore};
use tsundoku_core::torrents::Torrents;

/// Sent with a download in Seen in the Browser whenever it changes.
const SEEN_EVENT: &str = "browser-seen";
/// Sent when a browser connects or leaves, or when Take mode changes.
const STATUS_EVENT: &str = "browser-status-changed";

/// Started by a browser as its helper: passes messages between it and the running app until either side closes, and
/// answers the exit code. `None` for any other launch.
#[cfg(windows)]
pub fn helper_mode(identifier: &str) -> Option<i32> {
    use tsundoku_core::browser::helper;

    let args: Vec<String> = std::env::args().collect();
    if !helper::started_by_browser(&args, &host_name(identifier)) {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    Some(helper::run(
        identifier,
        &exe,
        crate::background::IN_TRAY_ARG,
    ))
}

/// The hand-over's state, for the commands.
pub struct Browser {
    bridge: Option<Arc<Bridge>>,
    helper: HelperRegistration,
    pipe_error: Option<String>,
    extension: ShippedExtension,
    settings: Arc<SettingsStore>,
}

struct EventListener {
    app: AppHandle,
}

impl BridgeListener for EventListener {
    fn seen(&self, download: &SeenDownload) {
        let _ = self.app.emit(SEEN_EVENT, download);
    }

    fn connections_changed(&self) {
        let _ = self.app.emit(STATUS_EVENT, ());
    }
}

struct QueueTakeSink {
    queue: Weak<DownloadQueue>,
    torrents: Weak<Torrents>,
}

impl TakeSink for QueueTakeSink {
    fn take_browser_download(&self, taken: TakenDirect) -> Result<i64, String> {
        let queue = self
            .queue
            .upgrade()
            .ok_or_else(|| "the download queue is closed".to_owned())?;
        queue.take_direct(taken).map_err(|error| error.to_string())
    }

    fn adopt_browser_download(&self, adopted: AdoptedDirect) -> Result<bool, String> {
        let queue = self
            .queue
            .upgrade()
            .ok_or_else(|| "the download queue is closed".to_owned())?;
        queue
            .adopt_direct(adopted)
            .map_err(|error| error.to_string())
    }

    fn is_valid_torrent(&self, bytes: &[u8]) -> bool {
        self.torrents
            .upgrade()
            .is_some_and(|torrents| torrents.is_valid_torrent_file(bytes))
    }

    fn take_browser_torrent(&self, name: &str, bytes: &[u8]) -> Result<bool, String> {
        let torrents = self
            .torrents
            .upgrade()
            .ok_or_else(|| "the torrent list is closed".to_owned())?;
        torrents
            .add_browser_file(name, bytes)
            .map(|added| added.added > 0 || added.already_here > 0)
            .map_err(|error| error.to_string())
    }

    fn take_browser_magnet(&self, link: &str) -> Result<bool, String> {
        let torrents = self
            .torrents
            .upgrade()
            .ok_or_else(|| "the torrent list is closed".to_owned())?;
        torrents
            .add_browser_magnet(link)
            .map(|added| added.added > 0 || added.already_here > 0)
            .map_err(|error| error.to_string())
    }

    fn browser_connected(&self) {
        if let Some(queue) = self.queue.upgrade() {
            queue.browser_connected();
        }
    }
}

/// Registers this exe as the browser's helper and listens for it, connecting the bridge to `queue` and `torrents` for
/// Take/Adopt and live cookie queries. A failure leaves the browser's downloads as they are and is shown in
/// Settings → Browser.
pub fn start(
    app: &AppHandle,
    folder: PathBuf,
    settings: Arc<SettingsStore>,
    queue: Arc<DownloadQueue>,
    torrents: Arc<Torrents>,
) {
    let identifier = app.config().identifier.clone();
    let helper = register(&folder, &identifier);
    // The extension to install, packed for this copy's helper.
    let packed = extension::write(&folder, &host_name(&identifier));
    let extension = ShippedExtension {
        version: extension::version(),
        file: packed.as_ref().ok().map(|file| file.display().to_string()),
        error: packed.err().map(|error| error.to_string()),
    };
    let take = settings.get().browser.take;
    let bridge = Bridge::new(
        folder,
        app.package_info().version.to_string(),
        Some(extension.version.clone()),
        take,
        Arc::new(EventListener { app: app.clone() }),
        Arc::new(QueueTakeSink {
            queue: Arc::downgrade(&queue),
            torrents: Arc::downgrade(&torrents),
        }),
    )
    .ok();
    if let Some(bridge) = &bridge {
        let cloned = Arc::clone(bridge);
        let cookies: Arc<dyn BrowserCookies> = cloned;
        queue.set_browser_cookies(Arc::downgrade(&cookies));
    }
    let pipe_error = match &bridge {
        Some(bridge) => listen(bridge, &identifier).err(),
        None => Some("Tsundoku's web client couldn't start".to_owned()),
    };
    app.manage(Browser {
        bridge,
        helper,
        pipe_error,
        extension,
        settings,
    });
}

#[cfg(windows)]
fn register(folder: &std::path::Path, identifier: &str) -> HelperRegistration {
    use tsundoku_core::torrents::handlers::WindowsAssociations;

    let registered = std::env::current_exe().and_then(|exe| {
        tsundoku_core::browser::register(&WindowsAssociations, folder, identifier, &exe)
    });
    match registered {
        Ok(_) => HelperRegistration::Registered,
        Err(error) => HelperRegistration::Failed {
            error: error.to_string(),
        },
    }
}

#[cfg(not(windows))]
fn register(_folder: &std::path::Path, _identifier: &str) -> HelperRegistration {
    HelperRegistration::Unsupported
}

#[cfg(windows)]
fn listen(bridge: &Arc<Bridge>, identifier: &str) -> Result<(), String> {
    bridge
        .listen(&tsundoku_core::browser::pipe_name(identifier))
        .map_err(|error| error.to_string())
}

#[cfg(not(windows))]
fn listen(_bridge: &Arc<Bridge>, _identifier: &str) -> Result<(), String> {
    Ok(())
}

/// Where the hand-over stands.
#[tauri::command]
pub fn browser_status(browser: State<'_, Browser>) -> BrowserStatus {
    BrowserStatus::new(
        browser.helper.clone(),
        browser.pipe_error.clone(),
        browser.settings.get().browser.take,
        browser
            .bridge
            .as_ref()
            .and_then(|bridge| bridge.last_connection()),
        browser
            .bridge
            .as_ref()
            .is_some_and(|bridge| bridge.is_connected()),
        browser.extension.clone(),
    )
}

/// Saves Settings → Browser and pushes Look/Take mode to any connected extension.
#[tauri::command]
pub fn set_browser_options(
    browser: State<'_, Browser>,
    options: BrowserSettings,
) -> Result<BrowserSettings, String> {
    browser
        .settings
        .update(|settings| settings.browser = options)
        .map_err(|error| error.to_string())?;
    if let Some(bridge) = &browser.bridge {
        bridge.set_take(options.take);
    }
    Ok(options)
}

/// Shows the packed extension in its folder, for installing it in the browser.
#[tauri::command]
pub async fn show_browser_extension(browser: State<'_, Browser>) -> Result<(), String> {
    let Some(file) = browser.extension.file.clone().map(PathBuf::from) else {
        return Err(browser.extension.error.clone().unwrap_or_default());
    };
    crate::shell::in_background(
        move || crate::shell::show_in_folders(&[file]).map_err(|error| error.to_string()),
        |error| error,
    )
    .await
}

/// What the browser offered since Tsundoku started, newest first.
#[tauri::command]
pub fn browser_seen(browser: State<'_, Browser>) -> Vec<SeenDownload> {
    browser
        .bridge
        .as_ref()
        .map(|bridge| bridge.seen())
        .unwrap_or_default()
}
