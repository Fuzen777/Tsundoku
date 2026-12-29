//! Settings → Appearance: whether Tsundoku is light, dark, or follows Windows, what shows behind its window in each
//! theme (Fuzen-Kit's backdrop plugin), and its accent color. The window takes the theme here
//! (`DWMWA_USE_IMMERSIVE_DARK_MODE` and WebView2's preferred color scheme) and the saved backdrop at startup; the UI
//! switches the backdrop from then on (`setBackdrop` in `src/theme.ts`), in step with its own colors.

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, State, Webview, WebviewWindow};
use tauri_plugin_fuzen_backdrop::Backdrop;
use tsundoku_core::browser::ResolvedTheme;
use tsundoku_core::downloads::DownloadError;
use tsundoku_core::settings::{AppearanceSettings, SettingsStore, Theme, WindowBackdrop};
use tsundoku_core::system;

/// Shows the saved backdrop of the theme the window opens in, before the page loads.
pub(crate) fn show_saved_backdrop(window: &WebviewWindow, saved: &AppearanceSettings) {
    let choice = match resolve_theme(window.app_handle(), saved.theme) {
        Some(ResolvedTheme::Light) => saved.backdrops.light,
        Some(ResolvedTheme::Dark) | None => saved.backdrops.dark,
    };
    let backdrop = match choice.backdrop {
        WindowBackdrop::Solid => Backdrop::Solid,
        WindowBackdrop::Mica => Backdrop::Mica,
        WindowBackdrop::MicaAlt => Backdrop::MicaAlt,
        WindowBackdrop::Acrylic => Backdrop::Acrylic,
    };
    let webview: &Webview = window.as_ref();
    tauri_plugin_fuzen_backdrop::set_backdrop(&webview.window(), backdrop);
}

/// Maps a Tauri window theme to Tsundoku's `ResolvedTheme`.
pub fn resolved_from_tauri_theme(theme: tauri::Theme) -> ResolvedTheme {
    match theme {
        tauri::Theme::Dark => ResolvedTheme::Dark,
        _ => ResolvedTheme::Light,
    }
}

/// Resolves the concrete light/dark theme Tsundoku currently renders for `theme`, falling back to Windows'
/// `AppsUseLightTheme` registry value when `Theme::Auto` is active and the main window is not yet available.
pub fn resolve_theme(app: &AppHandle, theme: Theme) -> Option<ResolvedTheme> {
    match theme {
        Theme::Light => Some(ResolvedTheme::Light),
        Theme::Dark => Some(ResolvedTheme::Dark),
        Theme::Auto => app
            .get_webview_window("main")
            .and_then(|window| window.theme().ok())
            .map(resolved_from_tauri_theme)
            .or_else(|| {
                system::windows_prefers_dark().map(|dark| {
                    if dark {
                        ResolvedTheme::Dark
                    } else {
                        ResolvedTheme::Light
                    }
                })
            }),
    }
}

/// Gives the window the theme: Light or Dark, or `None` for Windows' own, which it then follows as it changes.
pub fn apply_theme(window: &WebviewWindow, theme: Theme) -> tauri::Result<()> {
    window.set_theme(match theme {
        Theme::Auto => None,
        Theme::Light => Some(tauri::Theme::Light),
        Theme::Dark => Some(tauri::Theme::Dark),
    })
}

/// Settings → Appearance.
#[tauri::command]
pub fn appearance_options(settings: State<'_, Arc<SettingsStore>>) -> AppearanceSettings {
    settings.get().appearance
}

/// Saves Settings → Appearance and gives the window the theme right away.
#[tauri::command]
pub fn save_appearance_options(
    app: AppHandle,
    settings: State<'_, Arc<SettingsStore>>,
    options: AppearanceSettings,
) -> Result<AppearanceSettings, DownloadError> {
    let options = options.checked();
    settings
        .update(|settings| settings.appearance = options.clone())
        .map_err(|error| DownloadError::Storage {
            detail: error.to_string(),
        })?;
    if let Some(window) = app.get_webview_window("main") {
        apply_theme(&window, options.theme).map_err(|error| DownloadError::Unexpected {
            detail: error.to_string(),
        })?;
    }
    if let Some(overlay) = app.get_webview_window(tauri_plugin_fuzen_notifications::OVERLAY_LABEL) {
        let _ = apply_theme(&overlay, options.theme);
        let _ = app.emit_to(
            tauri_plugin_fuzen_notifications::OVERLAY_LABEL,
            "appearance-changed",
            &options,
        );
    }
    if let Some(browser) = app.try_state::<crate::browser::Browser>() {
        browser.appearance_changed(&options, resolve_theme(&app, options.theme));
    }
    Ok(options)
}
