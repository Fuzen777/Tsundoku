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

/// The first build of Windows 10 (1809) whose composition supports Acrylic translucency.
pub const FIRST_ACRYLIC_WINDOWS_BUILD: u32 = 17763;

/// The first build of Windows 11, whose registry still calls it Windows 10.
pub const FIRST_WINDOWS_11_BUILD: u32 = 22000;

/// Windows' build number (from `CurrentBuild` in the registry), or `None` when it can't be read or on another OS.
#[cfg(windows)]
pub fn windows_build() -> Option<u32> {
    const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    parse_windows_build(registry::text(KEY, "CurrentBuild").as_deref())
}

/// Not on Windows: no Windows build number.
#[cfg(not(windows))]
pub fn windows_build() -> Option<u32> {
    None
}

fn parse_windows_build(build: Option<&str>) -> Option<u32> {
    build
        .map(str::trim)
        .filter(|build| !build.is_empty())?
        .parse()
        .ok()
}

/// Whether a Windows build supports Windows 11's Mica window backdrop.
pub fn supports_mica_backdrop(build: Option<u32>) -> bool {
    build.is_some_and(|build| build >= FIRST_WINDOWS_11_BUILD)
}

/// Whether a Windows build supports Acrylic translucency (Windows 10 v1809+ and Windows 11).
pub fn supports_translucent_backdrop(build: Option<u32>) -> bool {
    build.is_some_and(|build| build >= FIRST_ACRYLIC_WINDOWS_BUILD)
}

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
        HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
    };

    /// A text value under `HKEY_LOCAL_MACHINE`.
    pub fn text(key: &str, name: &str) -> Option<String> {
        let data = value(key, name, RRF_RT_REG_SZ)?;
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
        let data = value(key, name, RRF_RT_REG_DWORD)?;
        Some(u32::from_le_bytes(data.get(..4)?.try_into().ok()?))
    }

    fn value(key: &str, name: &str, kind: u32) -> Option<Vec<u8>> {
        let key = wide(key);
        let name = wide(name);
        let mut size = 0u32;
        // SAFETY: the key and name are NUL-terminated and live through both calls; the first only reads the size, and
        // the second writes at most `size` bytes into `data`, which has that many.
        unsafe {
            let status = RegGetValueW(
                HKEY_LOCAL_MACHINE,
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
                HKEY_LOCAL_MACHINE,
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
    fn detects_backdrop_support_from_windows_build() {
        assert!(!supports_mica_backdrop(None));
        assert!(!supports_translucent_backdrop(None));

        assert!(!supports_mica_backdrop(Some(17134)));
        assert!(!supports_translucent_backdrop(Some(17134)));

        assert!(!supports_mica_backdrop(Some(17763)));
        assert!(supports_translucent_backdrop(Some(17763)));
        assert!(!supports_mica_backdrop(Some(19045)));
        assert!(supports_translucent_backdrop(Some(19045)));

        assert!(supports_mica_backdrop(Some(22000)));
        assert!(supports_translucent_backdrop(Some(22000)));
        assert!(supports_mica_backdrop(Some(26100)));
        assert!(supports_translucent_backdrop(Some(26100)));

        assert_eq!(parse_windows_build(Some(" 26100 ")), Some(26100));
        assert_eq!(parse_windows_build(Some("")), None);
        assert_eq!(parse_windows_build(None), None);
    }
}
