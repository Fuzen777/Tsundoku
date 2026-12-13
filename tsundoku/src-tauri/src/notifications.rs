//! Windows notification identity (`AppUserModelId`) and icon registration, process AUMID initialization, and
//! repair of broken Start Menu shortcuts so toast notifications and Action Center never show a broken image.

use std::path::Path;

#[cfg(windows)]
use std::io;

#[cfg(windows)]
use tsundoku_core::debug_log::{self, Area};
#[cfg(windows)]
use tsundoku_core::notifications as core_notifications;
#[cfg(windows)]
use tsundoku_core::torrents::handlers::WindowsAssociations;

#[cfg(windows)]
const NOTIFICATION_ICON_PNG: &[u8] = include_bytes!("../icons/128x128.png");

/// Sets the running process's explicit `AppUserModelId` on Windows before any UI or notification is built, skipping
/// Cargo dev/release target builds so they never assume the installed app's notification identity.
pub fn set_process_aumid(identifier: &str) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
        use windows::core::HSTRING;

        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        if !core_notifications::should_register_aumid(&exe) {
            return;
        }
        let app_id = HSTRING::from(identifier);
        // SAFETY: `app_id` is a valid NUL-terminated UTF-16 HSTRING for the duration of the Win32 call.
        let _ = unsafe { SetCurrentProcessExplicitAppUserModelID(&app_id) };
    }
    #[cfg(not(windows))]
    let _ = identifier;
}

/// Writes `icon_file` into the data folder, registers `HKCU\Software\Classes\AppUserModelId\<identifier>` for this
/// copy, and repairs a broken per-user Start Menu shortcut sharing the same AUMID (without creating a new one).
pub fn register(identifier: &str, icon_file: &Path) {
    #[cfg(windows)]
    {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        if !core_notifications::should_register_aumid(&exe) {
            return;
        }
        if let Err(error) = core_notifications::register(
            &WindowsAssociations,
            identifier,
            icon_file,
            NOTIFICATION_ICON_PNG,
        ) && debug_log::writing()
        {
            debug_log::write(
                Area::App,
                format_args!("Couldn't register notification icon for {identifier}: {error}"),
            );
        }
        if let Some(app_data) = std::env::var_os("APPDATA") {
            let shortcut = Path::new(&app_data)
                .join(r"Microsoft\Windows\Start Menu\Programs")
                .join(format!("{}.lnk", core_notifications::DISPLAY_NAME));
            match repair_broken_shortcut_at(&shortcut, identifier, &exe) {
                Ok(true) if debug_log::writing() => {
                    debug_log::write(
                        Area::App,
                        format_args!(
                            "Repaired broken Start Menu shortcut notification target at {}",
                            shortcut.display()
                        ),
                    );
                }
                Ok(_) => {}
                Err(error) if debug_log::writing() => {
                    debug_log::write(
                        Area::App,
                        format_args!(
                            "Couldn't check Start Menu shortcut {}: {error}",
                            shortcut.display()
                        ),
                    );
                }
                Err(_) => {}
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (identifier, icon_file);
    }
}

/// Removes the installed copy's `AppUserModelId` registry entry during NSIS uninstall if it still owns it.
pub fn unregister_installed(identifier: &str) {
    #[cfg(windows)]
    if let Some(icon_file) = core_notifications::installed_icon_file(identifier) {
        let _ = core_notifications::unregister(&WindowsAssociations, identifier, &icon_file);
    }
    #[cfg(not(windows))]
    let _ = identifier;
}

#[cfg(windows)]
mod com_shortcut {
    use super::*;
    use std::path::PathBuf;
    use windows::Win32::Foundation::{PROPERTYKEY, RPC_E_CHANGED_MODE, S_FALSE, S_OK};
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
        CoInitializeEx, CoUninitialize, IPersistFile, STGM_READ, STGM_READWRITE,
    };
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::{BSTR, GUID, HSTRING, Interface};

    /// `System.AppUserModel.ID` (`{9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3}`, pid 5).
    pub(super) const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
        pid: 5,
    };

    struct Com {
        initialized: bool,
    }

    impl Com {
        fn start() -> io::Result<Self> {
            // SAFETY: initializes COM on the current thread; cleaned up on Drop only if initialized here.
            let hr =
                unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
            if hr == S_OK || hr == S_FALSE {
                Ok(Self { initialized: true })
            } else if hr == RPC_E_CHANGED_MODE {
                Ok(Self { initialized: false })
            } else {
                Err(io::Error::other(format!("COM init failed: {hr:?}")))
            }
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            if self.initialized {
                // SAFETY: matches a successful CoInitializeEx on this thread.
                unsafe { CoUninitialize() };
            }
        }
    }

    fn com_error(what: &str, error: windows::core::Error) -> io::Error {
        io::Error::other(format!("{what}: {error}"))
    }

    pub(super) fn read_target_and_aumid(shortcut: &Path) -> io::Result<(PathBuf, Option<String>)> {
        let _com = Com::start()?;
        let path = HSTRING::from(shortcut.as_os_str());
        // SAFETY: `Com` initialized COM on this thread; interface calls use valid pointers and HSTRINGs.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|error| com_error("create ShellLink", error))?;
            let persist: IPersistFile = link
                .cast()
                .map_err(|error| com_error("cast IPersistFile", error))?;
            persist
                .Load(&path, STGM_READ)
                .map_err(|error| com_error("load shortcut", error))?;

            let mut target_buf = [0u16; 4096];
            link.GetPath(&mut target_buf, std::ptr::null_mut(), 0)
                .map_err(|error| com_error("read shortcut target", error))?;
            let len = target_buf
                .iter()
                .position(|&ch| ch == 0)
                .unwrap_or(target_buf.len());
            let target = PathBuf::from(String::from_utf16_lossy(&target_buf[..len]));

            let store: IPropertyStore = link
                .cast()
                .map_err(|error| com_error("cast IPropertyStore", error))?;
            let aumid = match store.GetValue(&PKEY_APP_USER_MODEL_ID) {
                Ok(value) => BSTR::try_from(&value).ok().map(|bstr| bstr.to_string()),
                Err(_) => None,
            };
            Ok((target, aumid))
        }
    }

    /// Repairs `shortcut` when it exists, carries `identifier` as `System.AppUserModel.ID`, and points to a missing
    /// target executable. Returns `Ok(true)` if repaired, `Ok(false)` if left untouched.
    pub(super) fn repair_broken_shortcut_at(
        shortcut: &Path,
        identifier: &str,
        exe: &Path,
    ) -> io::Result<bool> {
        if !shortcut.is_file() {
            return Ok(false);
        }
        let (target, aumid) = read_target_and_aumid(shortcut)?;
        if !aumid
            .as_deref()
            .is_some_and(|id| id.eq_ignore_ascii_case(identifier))
        {
            return Ok(false);
        }
        if !target.as_os_str().is_empty() && target.exists() {
            return Ok(false);
        }

        let _com = Com::start()?;
        let shortcut_hstring = HSTRING::from(shortcut.as_os_str());
        let clean_exe = core_notifications::clean_windows_path(exe);
        let exe_hstring = HSTRING::from(&clean_exe);
        let work_dir = exe
            .parent()
            .map(core_notifications::clean_windows_path)
            .map(HSTRING::from);
        // SAFETY: `Com` initialized COM; HSTRINGs stay alive until all ShellLink and Save calls finish.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|error| com_error("create ShellLink", error))?;
            let persist: IPersistFile = link
                .cast()
                .map_err(|error| com_error("cast IPersistFile", error))?;
            persist
                .Load(&shortcut_hstring, STGM_READWRITE)
                .map_err(|error| com_error("load shortcut for repair", error))?;
            link.SetPath(&exe_hstring)
                .map_err(|error| com_error("set shortcut target", error))?;
            if let Some(dir) = &work_dir {
                link.SetWorkingDirectory(dir)
                    .map_err(|error| com_error("set shortcut working dir", error))?;
            }
            link.SetIconLocation(&exe_hstring, 0)
                .map_err(|error| com_error("set shortcut icon", error))?;
            persist
                .Save(&shortcut_hstring, true)
                .map_err(|error| com_error("save repaired shortcut", error))?;
        }
        Ok(true)
    }
}

#[cfg(windows)]
use com_shortcut::repair_broken_shortcut_at;

#[cfg(all(test, windows))]
mod tests {
    use super::com_shortcut::{
        PKEY_APP_USER_MODEL_ID, read_target_and_aumid, repair_broken_shortcut_at,
    };
    use std::fs;
    use std::path::{Path, PathBuf};
    use tsundoku_core::notifications::clean_windows_path;
    use windows::Win32::Foundation::{S_FALSE, S_OK};
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
        CoInitializeEx, CoUninitialize, IPersistFile,
    };
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::{HSTRING, Interface};

    struct TempDirGuard {
        path: PathBuf,
    }

    impl TempDirGuard {
        fn new(suffix: &str) -> Self {
            let unique = format!("tsundoku-notif-test-{}-{}", std::process::id(), suffix);
            let path = std::env::temp_dir().join(unique);
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            let canonical = fs::canonicalize(&path).unwrap();
            let path = PathBuf::from(clean_windows_path(&canonical));
            Self { path }
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn write_test_shortcut(shortcut: &Path, target: &Path, aumid: Option<&str>) {
        // SAFETY: isolated COM call in unit test operating strictly on temporary files under temp_dir.
        unsafe {
            let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            let uninit = hr == S_OK || hr == S_FALSE;
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.SetPath(&HSTRING::from(clean_windows_path(target)))
                .unwrap();
            link.SetIconLocation(&HSTRING::from(""), 0).unwrap();
            if let Some(id) = aumid {
                let store: IPropertyStore = link.cast().unwrap();
                let prop = PROPVARIANT::from(id);
                store.SetValue(&PKEY_APP_USER_MODEL_ID, &prop).unwrap();
                store.Commit().unwrap();
            }
            let persist: IPersistFile = link.cast().unwrap();
            persist
                .Save(&HSTRING::from(clean_windows_path(shortcut)), true)
                .unwrap();
            if uninit {
                CoUninitialize();
            }
        }
    }

    fn assert_same_windows_path(actual: &Path, expected: &Path) {
        assert_eq!(
            actual.to_string_lossy().to_ascii_lowercase(),
            clean_windows_path(expected).to_ascii_lowercase(),
        );
    }

    #[test]
    fn repairs_broken_shortcut_matching_aumid_and_preserves_aumid() {
        let dir = TempDirGuard::new("repairs-broken");
        let shortcut = dir.path.join("Tsundoku.lnk");
        let missing_target = dir.path.join("old").join("Tsundoku.exe");
        let new_exe = dir.path.join("new").join("Tsundoku.exe");
        fs::create_dir_all(new_exe.parent().unwrap()).unwrap();
        fs::write(&new_exe, b"exe").unwrap();

        let id = "io.github.fuzen777.tsundoku";
        write_test_shortcut(&shortcut, &missing_target, Some(id));

        let repaired = repair_broken_shortcut_at(&shortcut, id, &new_exe).unwrap();
        assert!(repaired);

        let (actual_target, actual_aumid) = read_target_and_aumid(&shortcut).unwrap();
        assert_same_windows_path(&actual_target, &new_exe);
        assert_eq!(actual_aumid.as_deref(), Some(id));
    }

    #[test]
    fn leaves_healthy_shortcut_or_different_aumid_untouched() {
        let dir = TempDirGuard::new("leaves-others");
        let id = "io.github.fuzen777.tsundoku";

        // Existing target -> untouched.
        let healthy = dir.path.join("Healthy.lnk");
        let existing_target = dir.path.join("existing.exe");
        let replacement_exe = dir.path.join("replacement.exe");
        fs::write(&existing_target, b"old").unwrap();
        fs::write(&replacement_exe, b"new").unwrap();
        write_test_shortcut(&healthy, &existing_target, Some(id));
        assert!(!repair_broken_shortcut_at(&healthy, id, &replacement_exe).unwrap());
        let (target_after, _) = read_target_and_aumid(&healthy).unwrap();
        assert_same_windows_path(&target_after, &existing_target);

        // Missing target but different AUMID -> untouched.
        let other = dir.path.join("Other.lnk");
        let missing_other = dir.path.join("missing-other.exe");
        write_test_shortcut(&other, &missing_other, Some("com.example.other"));
        assert!(!repair_broken_shortcut_at(&other, id, &replacement_exe).unwrap());
        let (other_after, _) = read_target_and_aumid(&other).unwrap();
        assert_same_windows_path(&other_after, &missing_other);
    }
}
