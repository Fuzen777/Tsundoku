//! The browser's downloads (Settings → Browser): `tsundoku_core::browser` exposed to the UI. At each start the app
//! registers itself as the browser's helper and listens on its pipe; started by a browser as that helper, the exe only
//! passes messages on (`helper_mode`), before anything of Tauri runs.

use std::path::PathBuf;
use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, State};
use tsundoku_core::browser::{
    Bridge, BridgeListener, BrowserStatus, HelperRegistration, SeenDownload, ShippedExtension,
    extension, host_name,
};
use tsundoku_core::data_folder::DataPaths;

/// Sent with a download in Seen in the Browser whenever it changes.
const SEEN_EVENT: &str = "browser-seen";
/// Sent when a browser connects or leaves.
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

/// Registers this exe as the browser's helper and listens for it. A failure leaves the browser's downloads as they
/// are and is shown in Settings → Browser.
pub fn start(app: &AppHandle, paths: &DataPaths) {
    let folder = paths.browser_extension_folder();
    let identifier = app.config().identifier.clone();
    let helper = register(&folder, &identifier);
    // The extension to install, packed for this copy's helper.
    let packed = extension::write(&folder, &host_name(&identifier));
    let extension = ShippedExtension {
        version: extension::version(),
        file: packed.as_ref().ok().map(|file| file.display().to_string()),
        error: packed.err().map(|error| error.to_string()),
    };
    let bridge = Bridge::new(
        folder,
        app.package_info().version.to_string(),
        Some(extension.version.clone()),
        Arc::new(EventListener { app: app.clone() }),
    )
    .ok();
    let pipe_error = match &bridge {
        Some(bridge) => listen(bridge, &identifier).err(),
        None => Some("Tsundoku's web client couldn't start".to_owned()),
    };
    app.manage(Browser {
        bridge,
        helper,
        pipe_error,
        extension,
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
    BrowserStatus {
        helper: browser.helper.clone(),
        pipe_error: browser.pipe_error.clone(),
        last: browser
            .bridge
            .as_ref()
            .and_then(|bridge| bridge.last_connection()),
        connected: browser
            .bridge
            .as_ref()
            .is_some_and(|bridge| bridge.is_connected()),
        extension: browser.extension.clone(),
    }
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
