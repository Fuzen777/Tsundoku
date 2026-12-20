//! Pause Everything's commands (`tsundoku_core::pause`): the title bar's Pause button and its right-click menu, and the
//! tray's Pause Everything, with what's paused sent to the UI and the tray whenever it changes.

use std::sync::{Arc, Mutex, PoisonError};

use tauri::{AppHandle, Emitter, Manager, State};
use tsundoku_core::downloads::{DownloadError, DownloadQueue};
use tsundoku_core::pause::{self, Paused};
use tsundoku_core::pending::PendingLinks;
use tsundoku_core::settings::SettingsStore;
use tsundoku_core::torrents::Torrents;
use tsundoku_core::watched::WatchedSources;

use crate::background;
use crate::torrents::off_the_window;

/// Sent with what's paused whenever it changes: from the title bar, the tray, or Watch Clipboard switched on or off.
const PAUSED_CHANGED_EVENT: &str = "paused-changed";

/// One change at a time, so two quick clicks each see what the other did.
static CHANGING: Mutex<()> = Mutex::new(());

/// What's paused now.
#[tauri::command]
pub fn paused(settings: State<'_, Arc<SettingsStore>>) -> Paused {
    settings.get().paused
}

/// The right-click menu: pauses or resumes each part as `paused` says. Off the window's thread, since pausing torrents
/// waits for the engine to hand over their resume data.
#[tauri::command]
pub async fn set_paused(app: AppHandle, paused: Paused) -> Result<Paused, DownloadError> {
    off_the_window(move || apply(&app, |_| paused)).await
}

/// The button's click: resumes transfers while any transfer is paused, else pauses transfers, leaving automation
/// monitors untouched.
#[tauri::command]
pub async fn toggle_transfers_paused(app: AppHandle) -> Result<Paused, DownloadError> {
    off_the_window(move || toggle_transfers(&app)).await
}

/// The button's click, and the tray's Pause Transfers. Waits for the engine: not on the window's thread.
pub fn toggle_transfers(app: &AppHandle) -> Result<Paused, DownloadError> {
    apply(app, Paused::toggled_transfers)
}

/// The tray's Pause Everything: everything resumed when anything is paused, else everything paused.
#[tauri::command]
pub async fn toggle_paused(app: AppHandle) -> Result<Paused, DownloadError> {
    off_the_window(move || toggle(&app)).await
}

/// The tray's Pause Everything. Waits for the engine: not on the window's thread.
pub fn toggle(app: &AppHandle) -> Result<Paused, DownloadError> {
    let watching = app.state::<Arc<PendingLinks>>().options().watch_clipboard;
    let scheduled_watched = app.state::<Arc<WatchedSources>>().schedule_enabled();
    apply(app, |now| now.toggled(watching, scheduled_watched))
}

fn apply(app: &AppHandle, wanted: impl FnOnce(Paused) -> Paused) -> Result<Paused, DownloadError> {
    let _changing = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    let result = pause::apply(
        wanted(current(app)),
        &app.state::<Arc<DownloadQueue>>(),
        &app.state::<Arc<Torrents>>(),
        &app.state::<Arc<PendingLinks>>(),
        &app.state::<Arc<WatchedSources>>(),
    );
    // What's saved, also when a part couldn't be saved.
    changed(app);
    result
}

/// Tells the UI and the tray what's paused now.
pub fn changed(app: &AppHandle) {
    let paused = current(app);
    let _ = app.emit(PAUSED_CHANGED_EVENT, paused);
    background::paused_changed(app, paused);
}

fn current(app: &AppHandle) -> Paused {
    app.try_state::<Arc<SettingsStore>>()
        .map(|settings| settings.get().paused)
        .unwrap_or_default()
}
