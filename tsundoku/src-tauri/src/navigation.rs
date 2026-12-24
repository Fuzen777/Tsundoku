//! Settings → General → Interface & Behavior → Start Page: which view the window opens on, and the working view
//! visited last, which Last Visited reopens (`NavigationSettings`).

use std::sync::Arc;

use tauri::State;
use tsundoku_core::settings::{NavigationSettings, SettingsStore, StartView};

#[tauri::command]
pub fn navigation_options(settings: State<'_, Arc<SettingsStore>>) -> NavigationSettings {
    settings.get().navigation
}

/// Saves the Start Page choice, keeping the last visited view.
#[tauri::command]
pub fn save_navigation_options(
    settings: State<'_, Arc<SettingsStore>>,
    options: NavigationSettings,
) -> Result<NavigationSettings, String> {
    settings
        .update(|settings| {
            settings.navigation = NavigationSettings {
                last_visited: settings.navigation.last_visited,
                ..options
            };
            settings.navigation.clone()
        })
        .map_err(|error| error.to_string())
}

/// Remembers a view just opened, if it's a working view (`StartView::is_working`).
#[tauri::command]
pub fn save_visited_view(
    settings: State<'_, Arc<SettingsStore>>,
    view: StartView,
) -> Result<(), String> {
    if !view.is_working() || settings.get().navigation.last_visited == Some(view) {
        return Ok(());
    }
    settings
        .update(|settings| settings.navigation.visited(view))
        .map_err(|error| error.to_string())
}
