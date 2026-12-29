//! Windows notification identity (`AppUserModelId`) and icon registration, delegating to
//! `tauri-plugin-fuzen-notifications::aumid` so all Fuzen apps share one tested implementation.

use std::path::Path;

#[cfg(windows)]
use tauri_plugin_fuzen_notifications::aumid;
#[cfg(windows)]
use tsundoku_core::debug_log::{self, Area};
#[cfg(windows)]
use tsundoku_core::notifications as core_notifications;

#[cfg(windows)]
const NOTIFICATION_ICON_PNG: &[u8] = if tsundoku_core::data_folder::IS_DEV_BUILD {
    include_bytes!("../icons/dev/128x128.png")
} else {
    include_bytes!("../icons/128x128.png")
};

/// Sets the running process's explicit `AppUserModelId` on Windows before any UI or notification is built, skipping
/// Cargo dev/release target builds so they never assume the installed app's notification identity.
pub fn set_process_aumid(identifier: &str) {
    #[cfg(windows)]
    aumid::set_process_aumid(identifier);
    #[cfg(not(windows))]
    let _ = identifier;
}

/// Writes `icon_file` into the data folder, registers `HKCU\Software\Classes\AppUserModelId\<identifier>` for this
/// copy, and repairs a broken per-user Start Menu shortcut sharing the same AUMID (without creating a new one).
pub fn register(identifier: &str, icon_file: &Path) {
    #[cfg(windows)]
    match aumid::register_windows_aumid(
        identifier,
        crate::background::APP_NAME,
        icon_file,
        NOTIFICATION_ICON_PNG,
        crate::background::APP_NAME,
    ) {
        Ok(true) if debug_log::writing() => {
            debug_log::write(
                Area::App,
                format_args!(
                    "Repaired broken Start Menu shortcut notification target for {identifier}"
                ),
            );
        }
        Ok(_) => {}
        Err(error) if debug_log::writing() => {
            debug_log::write(
                Area::App,
                format_args!("Couldn't register notification icon for {identifier}: {error}"),
            );
        }
        Err(_) => {}
    }
    #[cfg(not(windows))]
    let _ = (identifier, icon_file);
}

/// Removes the installed copy's `AppUserModelId` registry entry during NSIS uninstall if it still owns it.
pub fn unregister_installed(identifier: &str) {
    #[cfg(windows)]
    if let Some(icon_file) = core_notifications::installed_icon_file(identifier) {
        let _ = aumid::unregister_windows_aumid(identifier, &icon_file);
    }
    #[cfg(not(windows))]
    let _ = identifier;
}
