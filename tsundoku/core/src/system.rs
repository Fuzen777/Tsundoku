//! Facts about the PC, for Copy Details' bug reports.

/// Windows' name, edition, release and build, such as "Windows 11 Home 24H2 (build 26100.4061)", read from the
/// registry, where Windows keeps them for Settings → System → About.
#[cfg(windows)]
pub fn windows_version() -> String {
    const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    describe_windows(
        registry::text(KEY, "ProductName").as_deref(),
        registry::text(KEY, "DisplayVersion").as_deref(),
        registry::text(KEY, "CurrentBuild").as_deref(),
        registry::number(KEY, "UBR"),
    )
}

#[cfg(not(windows))]
pub fn windows_version() -> String {
    std::env::consts::OS.to_owned()
}

use serde::Serialize;
use ts_rs::TS;

/// `reg.exe` arguments used under UAC elevation to enable Windows Win32 Long Paths (`TSUN-107`).
pub const LONG_PATHS_REG_ARGS: &str = r#"add "HKLM\SYSTEM\CurrentControlSet\Control\FileSystem" /v LongPathsEnabled /t REG_DWORD /d 1 /f"#;

/// Copyable elevated PowerShell fallback shown when UAC is declined or unavailable (`TSUN-107`).
pub const LONG_PATHS_POWERSHELL_COMMAND: &str = r#"Set-ItemProperty -Path "HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem" -Name "LongPathsEnabled" -Value 1 -Type DWord"#;

const LONG_PATHS_UAC_TIMEOUT_MS: u32 = 30_000;

/// Live Windows Long Paths status exposed to Settings, First-Run Setup, and contextual banners (`TSUN-107`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LongPathsStatus {
    pub enabled: bool,
    pub offer_dismissed: bool,
    pub fallback_command: String,
}

/// Outcome of attempting to enable Windows Long Paths via UAC elevation (`TSUN-107`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum EnableLongPathsOutcome {
    Enabled,
    Cancelled,
    Failed { detail: String },
}

/// Why Tsundoku is prompting the user to enable Windows Long Paths (`TSUN-107`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum LongPathsNoticeKind {
    Truncated,
    PathTooLongError,
}

/// Event payload sent when a download truncates a filename for `MAX_PATH` or fails with a path-too-long error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LongPathsNotice {
    pub kind: LongPathsNoticeKind,
    pub item_title: String,
}

/// Returns current Windows Long Paths registry status and fallback command (`TSUN-107`).
pub fn long_paths_status(offer_dismissed: bool) -> LongPathsStatus {
    LongPathsStatus {
        enabled: long_paths_enabled(),
        offer_dismissed,
        fallback_command: LONG_PATHS_POWERSHELL_COMMAND.to_owned(),
    }
}

/// Exact Bandwidth, the optional service that measures everything Tsundoku sends and receives (`TSUN-198`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExactBandwidthStatus {
    /// Its service is installed, and works with this version.
    pub enabled: bool,
    /// The banner was dismissed, or the service turned off: Settings has it instead.
    pub offer_dismissed: bool,
    /// Why the installed service gives no figures, in Windows' words.
    pub problem: Option<String>,
}

/// What its service measures now, everything included, in bytes a second.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExactBandwidthSpeeds {
    pub down: f64,
    pub up: f64,
}

/// How turning it on or off went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum ExactBandwidthOutcome {
    Done,
    /// Windows' prompt was declined.
    Cancelled,
    Failed {
        detail: String,
    },
}

/// How a program started as admin ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Elevated {
    /// Windows didn't start it, with its error: `ELEVATION_CANCELLED` when the prompt was declined.
    NotStarted(u32),
    /// Its exit code, or `None` when it didn't end in time.
    Ended(Option<u32>),
}

/// Windows' error when its admin prompt is declined.
pub const ELEVATION_CANCELLED: u32 = 1223;

/// Runs a program as admin, without a window, through Windows' prompt. Waits for its end, `timeout_ms` at most once the
/// prompt is accepted.
#[cfg(windows)]
pub fn run_elevated(program: &std::ffi::OsStr, arguments: &str, timeout_ms: u32) -> Elevated {
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
    use windows_sys::Win32::UI::Shell::{
        SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let verb: Vec<u16> = "runas\0".encode_utf16().collect();
    let file: Vec<u16> = program.encode_wide().chain([0]).collect();
    let parameters: Vec<u16> = arguments.encode_utf16().chain([0]).collect();

    // SAFETY: plain data, for which all zeros is a valid value.
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = parameters.as_ptr();
    info.nShow = SW_HIDE;

    // SAFETY: all wide string buffers outlive the synchronous ShellExecuteExW call and handle cleanup.
    unsafe {
        if ShellExecuteExW(&mut info) == 0 {
            return Elevated::NotStarted(GetLastError());
        }
        if info.hProcess.is_null() {
            return Elevated::Ended(None);
        }
        let wait_result = WaitForSingleObject(info.hProcess, timeout_ms);
        let mut code = 0u32;
        let got_code = wait_result == 0 && GetExitCodeProcess(info.hProcess, &mut code) != 0;
        CloseHandle(info.hProcess);
        Elevated::Ended(got_code.then_some(code))
    }
}

/// Attempts a single elevated `reg.exe` write to set `LongPathsEnabled = 1`, then re-reads the registry (`TSUN-107`).
#[cfg(windows)]
pub fn enable_long_paths() -> EnableLongPathsOutcome {
    if long_paths_enabled() {
        return EnableLongPathsOutcome::Enabled;
    }
    let (launch_error, exit_code) = match run_elevated(
        "reg.exe".as_ref(),
        LONG_PATHS_REG_ARGS,
        LONG_PATHS_UAC_TIMEOUT_MS,
    ) {
        Elevated::NotStarted(error) => (Some(error), None),
        Elevated::Ended(code) => (None, code),
    };
    classify_enable_result(launch_error, exit_code, long_paths_enabled())
}

#[cfg(not(windows))]
pub fn enable_long_paths() -> EnableLongPathsOutcome {
    EnableLongPathsOutcome::Failed {
        detail: "Windows Long Paths is only available on Windows.".to_owned(),
    }
}

fn classify_enable_result(
    launch_error: Option<u32>,
    exit_code: Option<u32>,
    enabled_after: bool,
) -> EnableLongPathsOutcome {
    if enabled_after {
        return EnableLongPathsOutcome::Enabled;
    }
    if launch_error == Some(ELEVATION_CANCELLED) {
        return EnableLongPathsOutcome::Cancelled;
    }
    if let Some(error) = launch_error {
        return EnableLongPathsOutcome::Failed {
            detail: format!("Windows elevation failed (error {error})."),
        };
    }
    if let Some(code) = exit_code.filter(|&code| code != 0) {
        return EnableLongPathsOutcome::Failed {
            detail: format!("Registry update exited with status {code}."),
        };
    }
    EnableLongPathsOutcome::Failed {
        detail: "LongPathsEnabled is still disabled after the registry command ran.".to_owned(),
    }
}

/// Matches Windows/tool path-length error messages (`MAX_PATH` / WinError 206 / errno 36) (`TSUN-107`).
pub fn is_path_too_long_message(message: &str) -> bool {
    let lower = message.to_lowercase();
    [
        "os error 206",
        "winerror 206",
        "errno 36",
        "filename or extension is too long",
        "file name too long",
        "path too long",
        "path is too long",
        "exceeds 260",
        "max_path",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

/// Whether Windows lets programs that ask for it use paths longer than MAX_PATH (260 characters): Group Policy's "Enable
/// Win32 long paths", `LongPathsEnabled` under `HKLM\SYSTEM\CurrentControlSet\Control\FileSystem`, read and never
/// changed. Read each time, which is cheap, so turning it on or off takes effect at the next download.
#[cfg(windows)]
pub fn long_paths_enabled() -> bool {
    registry::number(
        r"SYSTEM\CurrentControlSet\Control\FileSystem",
        "LongPathsEnabled",
    ) == Some(1)
}

#[cfg(not(windows))]
pub fn long_paths_enabled() -> bool {
    false
}

/// A process running on this PC, as Windows' process list gives it.
#[cfg(windows)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RunningProcess {
    pub id: u32,
    pub parent: u32,
    /// Its program's file name, as "zen.exe".
    pub name: String,
}

/// Every process running now (a snapshot of Windows' list): for the clipboard watcher, which ignores Tsundoku's own
/// copies, and the browser helper, which names the browser that started it.
#[cfg(windows)]
pub(crate) fn processes() -> Vec<RunningProcess> {
    use std::mem;

    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    let mut processes = Vec::new();
    // SAFETY: a snapshot of the processes, closed below; the entry is sized as the calls require.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE || snapshot.is_null() {
            return processes;
        }
        let mut entry: PROCESSENTRY32W = mem::zeroed();
        entry.dwSize = mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = Process32FirstW(snapshot, &mut entry) != 0;
        while found {
            let name = &entry.szExeFile;
            let length = name
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(name.len());
            processes.push(RunningProcess {
                id: entry.th32ProcessID,
                parent: entry.th32ParentProcessID,
                name: String::from_utf16_lossy(&name[..length]),
            });
            found = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    processes
}

/// Whether a process is a packaged app's (from the Microsoft Store or an MSIX installer).
#[cfg(windows)]
pub(crate) fn is_packaged(process: u32) -> bool {
    use std::ptr;

    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_INSUFFICIENT_BUFFER};
    use windows_sys::Win32::Storage::Packaging::Appx::GetPackageFullName;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    // SAFETY: the handle is closed below; without a buffer, only the package name's length is asked for, which fails
    // for a process that has none.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if handle.is_null() {
            return false;
        }
        let mut length = 0u32;
        let asked = GetPackageFullName(handle, &raw mut length, ptr::null_mut());
        CloseHandle(handle);
        asked == ERROR_INSUFFICIENT_BUFFER
    }
}

/// What opens the app a process belongs to: its program, or for a packaged one, the app itself, since its program can't
/// be started from outside and moves with each version.
#[cfg(windows)]
pub(crate) fn opener_of(process: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS};
    use windows_sys::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };

    let mut text = vec![0u16; 1024];
    // SAFETY: the handle is closed below, and each call writes at most `length` characters into `text`.
    let (packaged, length) = unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if handle.is_null() {
            return None;
        }
        let mut length = text.len() as u32;
        let packaged =
            GetApplicationUserModelId(handle, &raw mut length, text.as_mut_ptr()) == ERROR_SUCCESS;
        if packaged {
            // It counts the ending NUL.
            length = length.saturating_sub(1);
        } else {
            length = text.len() as u32;
            if QueryFullProcessImageNameW(handle, 0, text.as_mut_ptr(), &raw mut length) == 0 {
                length = 0;
            }
        }
        CloseHandle(handle);
        (packaged, length as usize)
    };
    let name = String::from_utf16_lossy(&text[..length]);
    match (packaged, name.is_empty()) {
        (_, true) => None,
        (true, false) => Some(format!(r"shell:AppsFolder\{name}")),
        (false, false) => Some(name),
    }
}

/// Whether Windows apps use dark mode (`AppsUseLightTheme == 0`), or `None` when unreadable or not on Windows.
#[cfg(windows)]
pub fn windows_prefers_dark() -> Option<bool> {
    const KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    registry::user_number(KEY, "AppsUseLightTheme").map(|value| value == 0)
}

#[cfg(not(windows))]
pub fn windows_prefers_dark() -> Option<bool> {
    None
}

/// The first build of Windows 11, whose registry still calls it Windows 10.
pub const FIRST_WINDOWS_11_BUILD: u32 = 22000;

fn describe_windows(
    product: Option<&str>,
    release: Option<&str>,
    build: Option<&str>,
    revision: Option<u32>,
) -> String {
    let build = build.map(str::trim).filter(|build| !build.is_empty());
    let mut name = product
        .map(str::trim)
        .filter(|product| !product.is_empty())
        .unwrap_or("Windows")
        .to_owned();
    let windows_11 = build
        .and_then(|build| build.parse::<u32>().ok())
        .is_some_and(|build| build >= FIRST_WINDOWS_11_BUILD);
    if windows_11 {
        name = name.replacen("Windows 10", "Windows 11", 1);
    }
    if let Some(release) = release.map(str::trim).filter(|release| !release.is_empty()) {
        name = format!("{name} {release}");
    }
    match (build, revision) {
        (Some(build), Some(revision)) => format!("{name} (build {build}.{revision})"),
        (Some(build), None) => format!("{name} (build {build})"),
        (None, _) => name,
    }
}

#[cfg(windows)]
mod registry {
    use std::ptr;

    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
    };

    /// A text value under `HKEY_LOCAL_MACHINE`.
    pub fn text(key: &str, name: &str) -> Option<String> {
        let data = value(HKEY_LOCAL_MACHINE, key, name, RRF_RT_REG_SZ)?;
        let characters: Vec<u16> = data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .take_while(|&character| character != 0)
            .collect();
        Some(String::from_utf16_lossy(&characters))
    }

    /// A number (DWORD) value under `HKEY_LOCAL_MACHINE`.
    pub fn number(key: &str, name: &str) -> Option<u32> {
        let data = value(HKEY_LOCAL_MACHINE, key, name, RRF_RT_REG_DWORD)?;
        Some(u32::from_le_bytes(data.get(..4)?.try_into().ok()?))
    }

    /// A number (DWORD) value under `HKEY_CURRENT_USER`.
    pub fn user_number(key: &str, name: &str) -> Option<u32> {
        let data = value(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD)?;
        Some(u32::from_le_bytes(data.get(..4)?.try_into().ok()?))
    }

    fn value(root: HKEY, key: &str, name: &str, kind: u32) -> Option<Vec<u8>> {
        let key = wide(key);
        let name = wide(name);
        let mut size = 0u32;
        // SAFETY: the key and name are NUL-terminated and live through both calls; the first only reads the size, and
        // the second writes at most `size` bytes into `data`, which has that many.
        unsafe {
            let status = RegGetValueW(
                root,
                key.as_ptr(),
                name.as_ptr(),
                kind,
                ptr::null_mut(),
                ptr::null_mut(),
                &mut size,
            );
            if status != ERROR_SUCCESS {
                return None;
            }
            let mut data = vec![0u8; size as usize];
            let status = RegGetValueW(
                root,
                key.as_ptr(),
                name.as_ptr(),
                kind,
                ptr::null_mut(),
                data.as_mut_ptr().cast(),
                &mut size,
            );
            (status == ERROR_SUCCESS).then(|| {
                data.truncate(size as usize);
                data
            })
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_windows_11_though_the_registry_says_10() {
        assert_eq!(
            describe_windows(
                Some("Windows 10 Home"),
                Some("24H2"),
                Some("26100"),
                Some(4061)
            ),
            "Windows 11 Home 24H2 (build 26100.4061)"
        );
        assert_eq!(
            describe_windows(Some("Windows 10 Pro"), Some("22H2"), Some("19045"), None),
            "Windows 10 Pro 22H2 (build 19045)"
        );
        assert_eq!(describe_windows(None, None, None, None), "Windows");
    }

    #[cfg(windows)]
    #[test]
    fn reads_this_pcs_windows() {
        let version = windows_version();
        assert!(version.starts_with("Windows"), "{version}");
        assert!(version.contains("(build "), "{version}");
    }

    #[test]
    fn classifies_long_paths_uac_outcomes_and_path_errors() {
        assert_eq!(
            classify_enable_result(None, Some(0), true),
            EnableLongPathsOutcome::Enabled
        );
        assert_eq!(
            classify_enable_result(Some(1223), None, false),
            EnableLongPathsOutcome::Cancelled
        );
        assert!(matches!(
            classify_enable_result(Some(5), None, false),
            EnableLongPathsOutcome::Failed { detail } if detail.contains("error 5")
        ));
        assert!(matches!(
            classify_enable_result(None, Some(1), false),
            EnableLongPathsOutcome::Failed { detail } if detail.contains("status 1")
        ));
        assert!(matches!(
            classify_enable_result(None, Some(0), false),
            EnableLongPathsOutcome::Failed { .. }
        ));

        assert!(is_path_too_long_message(
            "The filename or extension is too long. (os error 206)"
        ));
        assert!(is_path_too_long_message(
            "ERROR: [Errno 36] File name too long"
        ));
        assert!(is_path_too_long_message("WinError 206 while creating path"));
        assert!(!is_path_too_long_message("HTTP Error 403: Forbidden"));

        assert!(LONG_PATHS_REG_ARGS.contains("LongPathsEnabled"));
        assert!(LONG_PATHS_POWERSHELL_COMMAND.contains("LongPathsEnabled"));
        assert_eq!(
            long_paths_status(true).fallback_command,
            LONG_PATHS_POWERSHELL_COMMAND
        );
    }
}
