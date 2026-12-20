//! Settings → Appearance: whether Tsundoku is light, dark, or follows Windows, its window backdrop (`Off`, `Mica`,
//! or `Translucent`), and its accent color. The window takes the theme and backdrop here (`DWMWA_USE_IMMERSIVE_DARK_MODE`,
//! Mica/Acrylic DWM effects and WebView2's preferred color scheme); the UI's colors follow on their own (`data-theme`
//! and `data-backdrop` in `src/theme.ts`), so they never wait on the WebView.

use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tsundoku_core::browser::ResolvedTheme;
use tsundoku_core::downloads::DownloadError;
use tsundoku_core::settings::{AppearanceSettings, SettingsStore, Theme, WindowBackdrop};
#[cfg(windows)]
use tsundoku_core::settings::{color_of_color_ref, color_ref_of};
use tsundoku_core::system;

/// Which Windows DWM backdrop effects this PC supports, and which one is currently applied to the main window.
pub(crate) struct Backdrop {
    supports_mica: bool,
    supports_translucent: bool,
    active: Mutex<WindowBackdrop>,
}

impl Backdrop {
    /// Reads Windows' build number once at startup without probing DWM, so `Off` never flashes Mica on launch.
    pub(crate) fn detect() -> Self {
        let build = system::windows_build();
        Self {
            supports_mica: system::supports_mica_backdrop(build),
            supports_translucent: system::supports_translucent_backdrop(build),
            active: Mutex::new(WindowBackdrop::Off),
        }
    }

    pub(crate) fn supports_mica(&self) -> bool {
        self.supports_mica
    }

    pub(crate) fn supports_translucent(&self) -> bool {
        self.supports_translucent
    }

    /// Switches the main window's live DWM backdrop when it differs from `active`, clearing the previous effect first.
    pub(crate) fn apply(
        &self,
        window: &WebviewWindow,
        requested: WindowBackdrop,
    ) -> WindowBackdrop {
        let target = match requested {
            WindowBackdrop::Off => WindowBackdrop::Off,
            WindowBackdrop::Mica if self.supports_mica => WindowBackdrop::Mica,
            WindowBackdrop::Translucent if self.supports_translucent => WindowBackdrop::Translucent,
            WindowBackdrop::Mica | WindowBackdrop::Translucent => WindowBackdrop::Off,
        };
        let mut active = self
            .active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if *active == target {
            return *active;
        }
        match *active {
            WindowBackdrop::Off => {}
            WindowBackdrop::Mica => {
                let _ = window_vibrancy::clear_mica(window);
            }
            WindowBackdrop::Translucent => {
                let _ = window_vibrancy::clear_acrylic(window);
            }
        }
        let applied = match target {
            WindowBackdrop::Off => WindowBackdrop::Off,
            WindowBackdrop::Mica => {
                if window_vibrancy::apply_mica(window, None).is_ok() {
                    WindowBackdrop::Mica
                } else {
                    let _ = window_vibrancy::clear_mica(window);
                    WindowBackdrop::Off
                }
            }
            WindowBackdrop::Translucent => {
                if window_vibrancy::apply_acrylic(window, None).is_ok() {
                    WindowBackdrop::Translucent
                } else {
                    let _ = window_vibrancy::clear_acrylic(window);
                    WindowBackdrop::Off
                }
            }
        };
        *active = applied;
        applied
    }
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

/// Saves Settings → Appearance and gives the window the theme and backdrop right away.
#[tauri::command]
pub fn save_appearance_options(
    app: AppHandle,
    settings: State<'_, Arc<SettingsStore>>,
    backdrop: State<'_, Backdrop>,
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
        backdrop.apply(&window, options.backdrop);
    }
    if let Some(overlay) = app.get_webview_window(crate::toast_overlay::OVERLAY_LABEL) {
        let _ = apply_theme(&overlay, options.theme);
        let _ = app.emit_to(
            crate::toast_overlay::OVERLAY_LABEL,
            "appearance-changed",
            &options,
        );
    }
    if let Some(browser) = app.try_state::<crate::browser::Browser>() {
        browser.appearance_changed(&options, resolve_theme(&app, options.theme));
    }
    Ok(options)
}

/// Opens Windows' color picker over the window, on `initial`, and answers the color chosen as `#rrggbb`, or `None` when
/// it was cancelled. WebView2 doesn't open a picker for a color input, so the custom accent's swatch asks here.
#[tauri::command]
pub async fn pick_color(app: AppHandle, initial: String) -> Option<String> {
    #[cfg(windows)]
    {
        // A window handle isn't `Send`; the picker only needs its value to sit over the window.
        let owner = app
            .get_webview_window("main")
            .and_then(|window| window.hwnd().ok())
            .map(|hwnd| hwnd.0 as isize)
            .unwrap_or_default();
        tauri::async_runtime::spawn_blocking(move || windows_color_picker::pick(owner, &initial))
            .await
            .ok()
            .flatten()
    }
    #[cfg(not(windows))]
    {
        let _ = (app, initial);
        None
    }
}

#[cfg(windows)]
mod windows_color_picker {
    use std::sync::Mutex;

    use windows_sys::Win32::UI::Controls::Dialogs::{
        CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW,
    };

    use super::{color_of_color_ref, color_ref_of};

    /// The picker's 16 custom colors, kept while the app runs, white to start with.
    static CUSTOM_COLORS: Mutex<[u32; 16]> = Mutex::new([0x00ff_ffff; 16]);

    /// Shows the picker, modal to `owner`, and blocks until it closes.
    pub fn pick(owner: isize, initial: &str) -> Option<String> {
        let mut custom_colors = CUSTOM_COLORS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut dialog = CHOOSECOLORW {
            lStructSize: size_of::<CHOOSECOLORW>() as u32,
            hwndOwner: owner as _,
            rgbResult: color_ref_of(initial).unwrap_or_default(),
            lpCustColors: custom_colors.as_mut_ptr(),
            Flags: CC_RGBINIT | CC_FULLOPEN,
            ..Default::default()
        };
        // SAFETY: `dialog` is filled in as ChooseColorW expects, and `lpCustColors` points at 16 colors that stay
        // locked until it returns.
        let chosen = unsafe { ChooseColorW(&mut dialog) } != 0;
        chosen.then(|| color_of_color_ref(dialog.rgbResult))
    }
}
