//! Opt-in automatic cleanup of strictly empty subfolders inside Tsundoku's chosen download folder
//! (`DownloadSettings::clean_up_empty_folders`).
//!
//! Only completely empty directories (zero files and zero remaining subfolders — preserving `desktop.ini`,
//! `Thumbs.db`, and any other file) are removed, bottom-up, without ever deleting the download folder root itself.
//! Unsafe roots (relative paths, drive/UNC roots, the user's home directory, and `WINDIR`), symlinks/junctions,
//! dot-folders, `Unfinished Torrents`, and folders in use by unfinished downloads or torrents are always skipped.

use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::debug_log::{self, Area};
use crate::settings::SettingsStore;
use crate::sync::lock;

/// How often the background cleaner sweeps while enabled.
pub const CLEANUP_EVERY: Duration = Duration::from_secs(60);

/// How long bursty move/delete/rename/download events wait before triggering one coalesced sweep.
const NUDGE_COALESCE: Duration = Duration::from_millis(500);

/// Outcome of a single cleanup sweep.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CleanupReport {
    pub removed: usize,
    pub skipped_unsafe_root: bool,
}

/// Case-insensitive normalized absolute path split into its root prefix and normal segments.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct NormalizedPath {
    root: String,
    segments: Vec<String>,
}

impl NormalizedPath {
    fn from_path(path: &Path) -> Option<Self> {
        let raw = path.to_string_lossy();
        let stripped = raw
            .strip_prefix(r"\\?\UNC\")
            .map(|rest| format!(r"\\{rest}"))
            .or_else(|| raw.strip_prefix(r"\\?\").map(str::to_owned));
        let cleaned = stripped.as_deref().map(Path::new).unwrap_or(path);
        if !cleaned.is_absolute() {
            return None;
        }
        let mut root = String::new();
        let mut segments: Vec<String> = Vec::new();
        for component in cleaned.components() {
            match component {
                Component::Prefix(prefix) => {
                    root.push_str(&prefix.as_os_str().to_string_lossy().to_lowercase());
                }
                Component::RootDir => root.push('\\'),
                Component::CurDir => {}
                Component::ParentDir => {
                    segments.pop();
                }
                Component::Normal(segment) => {
                    segments.push(segment.to_string_lossy().to_lowercase());
                }
            }
        }
        Some(Self { root, segments })
    }

    fn is_same_or_within(&self, ancestor: &Self) -> bool {
        self.root == ancestor.root
            && self.segments.len() >= ancestor.segments.len()
            && self.segments[..ancestor.segments.len()] == ancestor.segments[..]
    }

    fn joined_child(&self, name: &str) -> Self {
        let mut segments = self.segments.clone();
        segments.push(name.to_lowercase());
        Self {
            root: self.root.clone(),
            segments,
        }
    }
}

struct ProtectedPaths {
    subtrees: Vec<NormalizedPath>,
    ancestors: HashSet<NormalizedPath>,
}

impl ProtectedPaths {
    fn from_paths(paths: &[PathBuf]) -> Self {
        let mut subtrees = Vec::new();
        let mut ancestors = HashSet::new();
        for path in paths {
            let Some(key) = NormalizedPath::from_path(path) else {
                continue;
            };
            for len in 1..key.segments.len() {
                ancestors.insert(NormalizedPath {
                    root: key.root.clone(),
                    segments: key.segments[..len].to_vec(),
                });
            }
            subtrees.push(key);
        }
        Self {
            subtrees,
            ancestors,
        }
    }

    fn is_in_subtree(&self, key: &NormalizedPath) -> bool {
        self.subtrees
            .iter()
            .any(|subtree| key.is_same_or_within(subtree))
    }

    fn is_ancestor(&self, key: &NormalizedPath) -> bool {
        self.ancestors.contains(key)
    }
}

/// Whether `root` is safe to sweep for empty subfolders: absolute, not a drive or UNC share root, not the user's home
/// directory, and not `WINDIR` (or inside `WINDIR`). `Downloads` and subfolders inside it are explicitly allowed.
pub fn is_safe_cleanup_root(root: &Path, home_dir: Option<&Path>) -> bool {
    let Some(root_key) = NormalizedPath::from_path(root) else {
        return false;
    };
    if root_key.segments.is_empty() {
        return false;
    }
    if let Some(home_key) = home_dir.and_then(NormalizedPath::from_path)
        && root_key == home_key
    {
        return false;
    }
    if let Some(windir_key) =
        std::env::var_os("WINDIR").and_then(|value| NormalizedPath::from_path(Path::new(&value)))
        && root_key.is_same_or_within(&windir_key)
    {
        return false;
    }
    true
}

/// Removes strictly empty subfolders inside `root` bottom-up without ever deleting `root` itself.
pub fn clean_empty_subfolders(
    root: &Path,
    protected: &[PathBuf],
    home_dir: Option<&Path>,
) -> CleanupReport {
    if !is_safe_cleanup_root(root, home_dir) {
        if debug_log::verbose() {
            debug_log::write_verbose(
                Area::Downloads,
                format_args!(
                    "Skipped empty-folder cleanup for unsafe root: {}",
                    root.display()
                ),
            );
        }
        return CleanupReport {
            removed: 0,
            skipped_unsafe_root: true,
        };
    }
    let Some(root_key) = NormalizedPath::from_path(root) else {
        return CleanupReport {
            removed: 0,
            skipped_unsafe_root: true,
        };
    };
    let Ok(meta) = fs::symlink_metadata(root) else {
        return CleanupReport::default();
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return CleanupReport::default();
    }
    let prot = ProtectedPaths::from_paths(protected);
    let mut report = CleanupReport::default();
    walk_dir(root, &root_key, &prot, &mut report, true);
    if report.removed > 0 && debug_log::writing() {
        debug_log::write(
            Area::Downloads,
            format_args!(
                "Removed {} empty folder(s) in {}",
                report.removed,
                root.display()
            ),
        );
    }
    report
}

/// Post-order directory walk. Returns `true` only when `dir` itself was successfully removed.
fn walk_dir(
    dir: &Path,
    dir_key: &NormalizedPath,
    prot: &ProtectedPaths,
    report: &mut CleanupReport,
    is_root: bool,
) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    let mut has_remaining = false;
    for entry in entries {
        let Ok(entry) = entry else {
            has_remaining = true;
            continue;
        };
        let Ok(file_type) = entry.file_type() else {
            has_remaining = true;
            continue;
        };
        // Never traverse or remove symlinks or NTFS junctions.
        if file_type.is_symlink() || !file_type.is_dir() {
            has_remaining = true;
            continue;
        }
        let name = entry.file_name();
        let name_lossy = name.to_string_lossy();
        // Never descend into or delete dot-folders (e.g. .git).
        if name_lossy.starts_with('.') {
            has_remaining = true;
            continue;
        }
        let child_key = dir_key.joined_child(&name_lossy);
        if prot.is_in_subtree(&child_key) {
            has_remaining = true;
            continue;
        }
        let child_removed = walk_dir(&entry.path(), &child_key, prot, report, false);
        if !child_removed {
            has_remaining = true;
        }
    }
    if is_root || has_remaining || prot.is_ancestor(dir_key) {
        return false;
    }
    match fs::remove_dir(dir) {
        Ok(()) => {
            report.removed += 1;
            if debug_log::verbose() {
                debug_log::write_verbose(
                    Area::Downloads,
                    format_args!("Removed empty folder: {}", dir.display()),
                );
            }
            true
        }
        Err(_) => false,
    }
}

struct CleanerState {
    started: bool,
    stopped: bool,
    nudge_at: Option<Instant>,
    worker: Option<JoinHandle<()>>,
}

/// Background service that keeps empty subfolders cleared inside the download folder while opted in.
/// Parks with zero CPU/disk activity whenever `clean_up_empty_folders` is off.
pub struct FolderCleaner {
    settings: Arc<SettingsStore>,
    protected: Arc<dyn Fn() -> Vec<PathBuf> + Send + Sync>,
    home_dir: Option<PathBuf>,
    interval: Duration,
    coalesce: Duration,
    state: Mutex<CleanerState>,
    wake: Condvar,
}

impl FolderCleaner {
    pub fn new(
        settings: Arc<SettingsStore>,
        protected: Arc<dyn Fn() -> Vec<PathBuf> + Send + Sync>,
    ) -> Arc<Self> {
        Self::with_timings(
            settings,
            protected,
            dirs::home_dir(),
            CLEANUP_EVERY,
            NUDGE_COALESCE,
        )
    }

    pub(crate) fn with_timings(
        settings: Arc<SettingsStore>,
        protected: Arc<dyn Fn() -> Vec<PathBuf> + Send + Sync>,
        home_dir: Option<PathBuf>,
        interval: Duration,
        coalesce: Duration,
    ) -> Arc<Self> {
        Arc::new(Self {
            settings,
            protected,
            home_dir,
            interval,
            coalesce,
            state: Mutex::new(CleanerState {
                started: false,
                stopped: false,
                nudge_at: None,
                worker: None,
            }),
            wake: Condvar::new(),
        })
    }

    /// Starts the background cleaner thread once. If the option is already enabled, sweeps immediately on startup.
    pub fn start(self: &Arc<Self>) {
        let mut guard = lock(&self.state);
        if guard.started || guard.stopped {
            return;
        }
        guard.started = true;
        let cleaner = Arc::clone(self);
        let handle = thread::Builder::new()
            .name("folder-cleanup".to_owned())
            .spawn(move || cleaner.run())
            .ok();
        guard.worker = handle;
    }

    /// Requests a coalesced cleanup sweep after a download/torrent/history/package change.
    pub fn nudge(&self) {
        if !self.settings.get().downloads.clean_up_empty_folders {
            return;
        }
        let target = Instant::now() + self.coalesce;
        let mut guard = lock(&self.state);
        if guard.stopped {
            return;
        }
        guard.nudge_at = Some(match guard.nudge_at {
            Some(existing) => existing.min(target),
            None => target,
        });
        self.wake.notify_all();
    }

    /// Wakes the worker after download settings change: sweeps immediately when enabled, or parks when disabled.
    pub fn settings_changed(&self) {
        let enabled = self.settings.get().downloads.clean_up_empty_folders;
        let mut guard = lock(&self.state);
        if guard.stopped {
            return;
        }
        guard.nudge_at = enabled.then(Instant::now);
        self.wake.notify_all();
    }

    /// Runs one sweep synchronously if the option is currently enabled.
    pub fn sweep_now(&self) -> CleanupReport {
        if !self.settings.get().downloads.clean_up_empty_folders {
            return CleanupReport::default();
        }
        let root = self.settings.get().downloads.resolved_folder();
        let protected = (self.protected)();
        clean_empty_subfolders(&root, &protected, self.home_dir.as_deref())
    }

    /// Stops the background thread and waits for it to exit cleanly.
    pub fn shut_down(&self) {
        let worker = {
            let mut guard = lock(&self.state);
            guard.stopped = true;
            guard.nudge_at = None;
            self.wake.notify_all();
            guard.worker.take()
        };
        if let Some(worker) = worker {
            let _ = worker.join();
        }
    }

    fn run(&self) {
        let mut last_sweep = Instant::now();
        if self.settings.get().downloads.clean_up_empty_folders {
            self.sweep_now();
            last_sweep = Instant::now();
        }
        loop {
            {
                let mut guard = lock(&self.state);
                if guard.stopped {
                    break;
                }
                if !self.settings.get().downloads.clean_up_empty_folders {
                    guard.nudge_at = None;
                    drop(self.wake.wait(guard));
                    continue;
                }
                if let Some(deadline) = guard.nudge_at {
                    let now = Instant::now();
                    if now >= deadline {
                        guard.nudge_at = None;
                    } else {
                        drop(self.wake.wait_timeout(guard, deadline - now));
                        continue;
                    }
                } else {
                    let elapsed = last_sweep.elapsed();
                    if elapsed < self.interval {
                        let remaining = self.interval - elapsed;
                        let (guard, timeout) = self.wake.wait_timeout(guard, remaining).unwrap();
                        if !(timeout.timed_out() && !guard.stopped && guard.nudge_at.is_none()) {
                            continue;
                        }
                    }
                }
            }
            self.sweep_now();
            last_sweep = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SettingsStore;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn wait_until(label: &str, timeout: Duration, mut check: impl FnMut() -> bool) {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if check() {
                return;
            }
            thread::sleep(Duration::from_millis(15));
        }
        panic!("timed out waiting for {label}");
    }

    #[test]
    fn rejects_unsafe_roots_and_allows_downloads_and_subfolders() {
        let home = Path::new(r"C:\Users\Fuzen");
        assert!(!is_safe_cleanup_root(Path::new(""), Some(home)));
        assert!(!is_safe_cleanup_root(
            Path::new(r"relative\dir"),
            Some(home)
        ));
        assert!(!is_safe_cleanup_root(Path::new(r"C:\"), Some(home)));
        assert!(!is_safe_cleanup_root(Path::new(r"D:\"), Some(home)));
        assert!(!is_safe_cleanup_root(
            Path::new(r"\\server\share\"),
            Some(home)
        ));
        assert!(!is_safe_cleanup_root(
            Path::new(r"C:\Users\Fuzen"),
            Some(home)
        ));
        assert!(!is_safe_cleanup_root(
            Path::new(r"c:\users\fuzen\"),
            Some(home)
        ));
        assert!(!is_safe_cleanup_root(
            Path::new(r"C:\Users\Fuzen\Downloads\.."),
            Some(home)
        ));
        if let Some(windir) = std::env::var_os("WINDIR") {
            let win = PathBuf::from(windir);
            assert!(!is_safe_cleanup_root(&win, Some(home)));
            assert!(!is_safe_cleanup_root(&win.join("Temp"), Some(home)));
        }

        assert!(is_safe_cleanup_root(
            Path::new(r"C:\Users\Fuzen\Downloads"),
            Some(home)
        ));
        assert!(is_safe_cleanup_root(
            Path::new(r"C:\Users\Fuzen\Downloads\Tsundoku"),
            Some(home)
        ));
        assert!(is_safe_cleanup_root(Path::new(r"D:\Downloads"), Some(home)));
    }

    #[test]
    fn removes_nested_empty_folders_bottom_up_keeping_root() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("Downloads");
        let deep = root.join("Programs").join("Old").join("Empty");
        let kept = root.join("Keep").join("File.txt");
        fs::create_dir_all(&deep).unwrap();
        fs::create_dir_all(root.join("Keep").join("EmptySibling")).unwrap();
        fs::write(&kept, b"data").unwrap();

        let report = clean_empty_subfolders(&root, &[], None);
        assert!(!report.skipped_unsafe_root);
        assert_eq!(report.removed, 4);
        assert!(root.is_dir(), "root itself is never removed");
        assert!(!root.join("Programs").exists());
        assert!(!root.join("Keep").join("EmptySibling").exists());
        assert!(kept.is_file());
    }

    #[test]
    fn preserves_folders_with_files_desktop_ini_and_thumbs_db() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("Downloads");
        let with_ini = root.join("DesktopIni");
        let with_thumbs = root.join("ThumbsDb");
        let nested_empty = with_ini.join("EmptyChild");
        fs::create_dir_all(&nested_empty).unwrap();
        fs::create_dir_all(&with_thumbs).unwrap();
        fs::write(with_ini.join("desktop.ini"), b"[ViewState]").unwrap();
        fs::write(with_thumbs.join("Thumbs.db"), b"thumb").unwrap();

        let report = clean_empty_subfolders(&root, &[], None);
        assert_eq!(report.removed, 1);
        assert!(!nested_empty.exists());
        assert!(with_ini.is_dir());
        assert!(with_thumbs.is_dir());
    }

    #[test]
    fn skips_dot_folders_and_nested_empty_dirs_inside_them() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("Downloads");
        let dot_empty = root.join(".git").join("objects").join("empty");
        let normal_empty = root.join("Empty");
        fs::create_dir_all(&dot_empty).unwrap();
        fs::create_dir_all(&normal_empty).unwrap();

        let report = clean_empty_subfolders(&root, &[], None);
        assert_eq!(report.removed, 1);
        assert!(!normal_empty.exists());
        assert!(dot_empty.is_dir());
    }

    #[cfg(windows)]
    #[test]
    fn skips_windows_directory_junctions_without_deleting_link_or_target() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("Downloads");
        let outside = temp.path().join("OutsideTarget");
        let inside_empty = outside.join("EmptyInside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&inside_empty).unwrap();
        let junction = root.join("Linked");
        let status = std::process::Command::new("cmd")
            .args([
                "/c",
                "mklink",
                "/J",
                &junction.to_string_lossy(),
                &outside.to_string_lossy(),
            ])
            .status()
            .unwrap();
        assert!(status.success(), "mklink /J failed");

        let report = clean_empty_subfolders(&root, &[], None);
        assert_eq!(report.removed, 0);
        assert!(fs::symlink_metadata(&junction).is_ok());
        assert!(inside_empty.is_dir(), "junction target must not be swept");

        let _ = fs::remove_dir(&junction);
    }

    #[test]
    fn protects_active_subtrees_and_ancestors_while_cleaning_siblings() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("Downloads");
        let unfinished = root.join("Unfinished Torrents");
        let active_parent = root.join("Active");
        let active_leaf = active_parent.join("Job");
        let active_sibling = active_parent.join("EmptySibling");
        let future_target = root.join("Queued").join("NotCreatedYet");
        let free_empty = root.join("FreeEmpty");
        fs::create_dir_all(unfinished.join("Sub")).unwrap();
        fs::create_dir_all(&active_leaf).unwrap();
        fs::create_dir_all(&active_sibling).unwrap();
        fs::create_dir_all(root.join("Queued")).unwrap();
        fs::create_dir_all(&free_empty).unwrap();

        let report = clean_empty_subfolders(
            &root,
            &[unfinished.clone(), active_leaf.clone(), future_target],
            None,
        );
        assert_eq!(report.removed, 2);
        assert!(!active_sibling.exists());
        assert!(!free_empty.exists());
        assert!(unfinished.join("Sub").is_dir());
        assert!(active_leaf.is_dir());
        assert!(
            root.join("Queued").is_dir(),
            "ancestor of not-yet-created protected folder stays"
        );
    }

    #[test]
    fn cleaner_parks_when_disabled_runs_on_toggle_nudge_and_interval_and_shuts_down() {
        let data = tempfile::tempdir().unwrap();
        let dl_root = tempfile::tempdir().unwrap();
        let root = dl_root.path().join("Downloads");
        fs::create_dir_all(&root).unwrap();
        let store = Arc::new(SettingsStore::open(data.path().join("settings.json")).unwrap());
        store
            .update(|settings| {
                settings.downloads.folder = Some(root.to_string_lossy().into_owned());
                settings.downloads.clean_up_empty_folders = false;
            })
            .unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_ref = Arc::clone(&calls);
        let cleaner = FolderCleaner::with_timings(
            Arc::clone(&store),
            Arc::new(move || {
                calls_ref.fetch_add(1, Ordering::Relaxed);
                Vec::new()
            }),
            None,
            Duration::from_millis(120),
            Duration::from_millis(40),
        );
        cleaner.start();
        let first = root.join("FirstEmpty");
        fs::create_dir_all(&first).unwrap();
        cleaner.nudge();
        thread::sleep(Duration::from_millis(150));
        assert!(first.is_dir(), "disabled cleaner must not touch folders");
        assert_eq!(calls.load(Ordering::Relaxed), 0);

        // Enabling sweeps immediately via settings_changed.
        store
            .update(|settings| settings.downloads.clean_up_empty_folders = true)
            .unwrap();
        cleaner.settings_changed();
        wait_until("initial toggle sweep", Duration::from_secs(2), || {
            !first.exists()
        });

        // Nudging cleans newly emptied folder.
        let second = root.join("SecondEmpty");
        fs::create_dir_all(&second).unwrap();
        cleaner.nudge();
        wait_until("nudged sweep", Duration::from_secs(2), || !second.exists());

        // Interval sweep catches externally emptied folder without a nudge.
        let third = root.join("ThirdEmpty");
        fs::create_dir_all(&third).unwrap();
        wait_until("interval sweep", Duration::from_secs(2), || !third.exists());

        cleaner.shut_down();
    }
}
