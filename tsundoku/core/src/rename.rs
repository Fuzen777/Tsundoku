//! Validation, extension preservation, and disk rename helpers shared by Pending, Downloads, History, and Torrents.

use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Where renaming a download or a torrent that followed the defaults (the catch-all rule, or the download folder)
/// would move it, now that its new name matches a rule of its own: the rename dialog offers it, ticked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RenameMove {
    pub folder: String,
    /// The rule the new name matches.
    pub rule_name: String,
}

/// Characters Windows refuses in a file or folder name, plus ASCII control characters.
const FORBIDDEN_CHARACTERS: &str = r#"<>:"/\|?*"#;

const WINDOWS_RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

const COMPOUND_EXTENSIONS: &[&str] = &[".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst"];

const MAX_NAME_CHARS: usize = 200;

/// Errors returned when renaming files or folders on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiskRenameError {
    Missing { path: String },
    NameTaken { path: String },
    Io { path: String, detail: String },
}

/// Validates and trims a file stem or folder name for Windows paths.
pub fn validate_name(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Name can't be empty".to_owned());
    }
    if trimmed == "." || trimmed == ".." {
        return Err("Name can't be '.' or '..'".to_owned());
    }
    if trimmed.ends_with('.') {
        return Err("Windows doesn't allow a trailing '.'".to_owned());
    }
    if trimmed.chars().count() > MAX_NAME_CHARS {
        return Err(format!("Name must be {MAX_NAME_CHARS} characters or fewer"));
    }
    if trimmed
        .chars()
        .any(|c| FORBIDDEN_CHARACTERS.contains(c) || c as u32 <= 0x1F)
    {
        return Err(r#"Name can't contain <>:"/\|?* or control characters"#.to_owned());
    }
    let stem = trimmed.split('.').next().unwrap_or(trimmed);
    if WINDOWS_RESERVED_NAMES
        .iter()
        .any(|reserved| stem.eq_ignore_ascii_case(reserved))
    {
        return Err(format!("{stem} is a reserved Windows device name"));
    }
    Ok(trimmed.to_owned())
}

/// Splits a file name into `(stem, extension_including_dot)` preserving compound `.tar.*` extensions when present.
pub fn stem_and_extension(file_name: &str) -> (&str, &str) {
    let lower = file_name.to_ascii_lowercase();
    for compound in COMPOUND_EXTENSIONS {
        if lower.ends_with(compound) && file_name.len() > compound.len() {
            let split_at = file_name.len() - compound.len();
            return file_name.split_at(split_at);
        }
    }
    if let Some((stem, ext)) = file_name.rsplit_once('.')
        && !stem.is_empty()
        && !ext.is_empty()
    {
        let split_at = file_name.len() - ext.len() - 1;
        return file_name.split_at(split_at);
    }
    (file_name, "")
}

/// Combines `new_stem` with the extension (if any) from `original_file_name`.
pub fn apply_stem(original_file_name: &str, new_stem: &str) -> String {
    let (_, ext) = stem_and_extension(original_file_name);
    format!("{new_stem}{ext}")
}

/// Windows-style case-insensitive path comparison.
pub fn same_path_ci(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

/// Whether `target` exists on disk as a different path than `source` (allows case-only renames on Windows).
pub fn target_collides(source: &Path, target: &Path) -> bool {
    !same_path_ci(source, target) && target.exists()
}

/// Whether every top-level entry directly inside `dir` belongs to one of `files`.
pub fn no_foreign_entries_in_dir(dir: &Path, files: &[PathBuf]) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    let mut allowed_top = std::collections::HashSet::new();
    for file in files {
        let Some(rel) = crate::relocate::moved_within(file, dir, Path::new("")) else {
            return false;
        };
        if let Some(first) = rel.components().next() {
            allowed_top.insert(first.as_os_str().to_string_lossy().to_lowercase());
        }
    }
    entries
        .flatten()
        .all(|entry| allowed_top.contains(&entry.file_name().to_string_lossy().to_lowercase()))
}

/// Picks `parent/Name (2)` etc. for a directory if `target` already exists.
fn free_dir_name(target: &Path) -> PathBuf {
    if !target.exists() {
        return target.to_owned();
    }
    let name = target
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    (2..)
        .map(|n| target.with_file_name(format!("{name} ({n})")))
        .find(|candidate| !candidate.exists())
        .unwrap_or_else(|| target.to_owned())
}

/// Renames a single file in place on disk, preserving its original extension.
pub fn rename_single_file(
    source: &Path,
    new_stem: &str,
    allow_free_name: bool,
) -> Result<PathBuf, DiskRenameError> {
    if !source.exists() {
        return Err(DiskRenameError::Missing {
            path: source.display().to_string(),
        });
    }
    let file_name = source
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or_else(|| DiskRenameError::Missing {
            path: source.display().to_string(),
        })?;
    let parent = source.parent().ok_or_else(|| DiskRenameError::Io {
        path: source.display().to_string(),
        detail: "file has no parent folder".to_owned(),
    })?;
    let mut target = parent.join(apply_stem(&file_name, new_stem));
    if target_collides(source, &target) {
        if allow_free_name {
            target = crate::downloads::free_name(&target);
        } else {
            return Err(DiskRenameError::NameTaken {
                path: target.display().to_string(),
            });
        }
    }
    if source != target {
        fs::rename(source, &target).map_err(|error| DiskRenameError::Io {
            path: target.display().to_string(),
            detail: error.to_string(),
        })?;
    }
    Ok(target)
}

/// Renames an existing dedicated folder `old_dir` in place to `new_name`, returning the rewritten `files` paths.
pub fn rename_folder_in_place(
    old_dir: &Path,
    new_name: &str,
    files: &[PathBuf],
    allow_free_name: bool,
) -> Result<Vec<PathBuf>, DiskRenameError> {
    if !old_dir.exists() {
        return Err(DiskRenameError::Missing {
            path: old_dir.display().to_string(),
        });
    }
    let parent = old_dir.parent().ok_or_else(|| DiskRenameError::Io {
        path: old_dir.display().to_string(),
        detail: "folder has no parent folder".to_owned(),
    })?;
    let mut target_dir = parent.join(new_name);
    if target_collides(old_dir, &target_dir) {
        if allow_free_name {
            target_dir = free_dir_name(&target_dir);
        } else {
            return Err(DiskRenameError::NameTaken {
                path: target_dir.display().to_string(),
            });
        }
    }
    if old_dir != target_dir {
        fs::rename(old_dir, &target_dir).map_err(|error| DiskRenameError::Io {
            path: target_dir.display().to_string(),
            detail: error.to_string(),
        })?;
    }
    Ok(files
        .iter()
        .map(|file| {
            crate::relocate::moved_within(file, old_dir, &target_dir)
                .unwrap_or_else(|| file.clone())
        })
        .collect())
}

/// Moves loose multi-file download entries currently inside `parent_dir` into a dedicated `parent_dir/new_name`
/// subfolder without renaming `parent_dir` itself.
pub fn move_files_into_new_subfolder(
    parent_dir: &Path,
    new_name: &str,
    files: &[PathBuf],
    allow_free_name: bool,
) -> Result<Vec<PathBuf>, DiskRenameError> {
    let mut target_dir = parent_dir.join(new_name);
    if target_dir.exists() {
        if allow_free_name {
            target_dir = free_dir_name(&target_dir);
        } else {
            return Err(DiskRenameError::NameTaken {
                path: target_dir.display().to_string(),
            });
        }
    }
    let existing: Vec<&PathBuf> = files.iter().filter(|path| path.exists()).collect();
    if existing.is_empty() {
        return Err(DiskRenameError::Missing {
            path: files
                .first()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
        });
    }
    for file in &existing {
        let rel = relative_to_ci(file, parent_dir).unwrap_or_else(|| {
            file.file_name()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("file"))
        });
        let dest = target_dir.join(rel);
        if dest.exists() {
            return Err(DiskRenameError::NameTaken {
                path: dest.display().to_string(),
            });
        }
    }

    fs::create_dir_all(&target_dir).map_err(|error| DiskRenameError::Io {
        path: target_dir.display().to_string(),
        detail: error.to_string(),
    })?;

    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut updated = Vec::with_capacity(files.len());
    for file in files {
        let rel = relative_to_ci(file, parent_dir).unwrap_or_else(|| {
            file.file_name()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("file"))
        });
        let dest = target_dir.join(rel);
        if !file.exists() {
            updated.push(dest);
            continue;
        }
        if let Some(parent) = dest.parent()
            && let Err(error) = fs::create_dir_all(parent)
        {
            rollback_moves(&moved, &target_dir);
            return Err(DiskRenameError::Io {
                path: parent.display().to_string(),
                detail: error.to_string(),
            });
        }
        if let Err(error) = fs::rename(file, &dest) {
            rollback_moves(&moved, &target_dir);
            return Err(DiskRenameError::Io {
                path: dest.display().to_string(),
                detail: error.to_string(),
            });
        }
        moved.push((file.clone(), dest.clone()));
        cleanup_empty_parents(file.parent(), parent_dir);
        updated.push(dest);
    }
    Ok(updated)
}

fn rollback_moves(moved: &[(PathBuf, PathBuf)], target_dir: &Path) {
    for (original, dest) in moved.iter().rev() {
        if let Some(parent) = original.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::rename(dest, original);
    }
    let _ = fs::remove_dir(target_dir);
}

fn cleanup_empty_parents(mut current: Option<&Path>, stop_at: &Path) {
    while let Some(dir) = current {
        if same_path_ci(dir, stop_at) {
            break;
        }
        if fs::remove_dir(dir).is_err() {
            break;
        }
        current = dir.parent();
    }
}

fn relative_to_ci(path: &Path, base: &Path) -> Option<PathBuf> {
    let mut parts = path.components();
    for part in base.components() {
        if matches!(part, Component::CurDir) {
            continue;
        }
        let candidate = parts.next()?;
        if !candidate.as_os_str().eq_ignore_ascii_case(part.as_os_str()) {
            return None;
        }
    }
    let rest = parts.as_path();
    (!rest.as_os_str().is_empty()).then(|| rest.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_windows_file_and_folder_names() {
        assert_eq!(validate_name("  My Video  ").unwrap(), "My Video");
        assert!(validate_name("").is_err());
        assert!(validate_name("   ").is_err());
        assert!(validate_name(".").is_err());
        assert!(validate_name("..").is_err());
        assert!(validate_name("bad.").is_err());
        assert!(validate_name("bad:name").is_err());
        assert!(validate_name("bad/name").is_err());
        assert!(validate_name(r"bad\name").is_err());
        assert!(validate_name("CON").is_err());
        assert!(validate_name("nul.txt").is_err());
        assert!(validate_name("a\nb").is_err());
        assert!(validate_name(&"a".repeat(201)).is_err());
    }

    #[test]
    fn preserves_compound_and_plain_extensions() {
        assert_eq!(stem_and_extension("video.mkv"), ("video", ".mkv"));
        assert_eq!(stem_and_extension("release.TAR.GZ"), ("release", ".TAR.GZ"));
        assert_eq!(stem_and_extension("noext"), ("noext", ""));
        assert_eq!(stem_and_extension(".hidden"), (".hidden", ""));
        assert_eq!(apply_stem("clip.webm", "Renamed"), "Renamed.webm");
        assert_eq!(apply_stem("pack.tar.xz", "Pack"), "Pack.tar.xz");
    }

    #[test]
    fn renames_single_file_and_refuses_collisions() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("first.mp4");
        let existing = dir.path().join("taken.mp4");
        fs::write(&src, b"one").unwrap();
        fs::write(&existing, b"two").unwrap();

        assert_eq!(
            rename_single_file(&src, "taken", false),
            Err(DiskRenameError::NameTaken {
                path: existing.display().to_string(),
            })
        );

        let free = rename_single_file(&src, "taken", true).unwrap();
        assert_eq!(free, dir.path().join("taken (2).mp4"));
        assert!(free.exists());
        assert!(!src.exists());

        // Case-only rename on Windows must succeed without colliding against itself.
        let cased = rename_single_file(&free, "Taken (2)", false).unwrap();
        assert_eq!(
            cased.file_name().unwrap().to_string_lossy(),
            "Taken (2).mp4"
        );
    }

    #[test]
    fn renames_dedicated_subfolder_and_moves_loose_files_into_new_subfolder() {
        let dir = tempfile::tempdir().unwrap();
        let pack_dir = dir.path().join("Old Pack");
        fs::create_dir_all(&pack_dir).unwrap();
        let f1 = pack_dir.join("01.jpg");
        let f2 = pack_dir.join("02.jpg");
        fs::write(&f1, b"a").unwrap();
        fs::write(&f2, b"b").unwrap();

        let renamed = rename_folder_in_place(&pack_dir, "New Pack", &[f1, f2], false).unwrap();
        assert_eq!(
            renamed,
            [
                dir.path().join("New Pack").join("01.jpg"),
                dir.path().join("New Pack").join("02.jpg"),
            ]
        );
        assert!(renamed[0].exists() && renamed[1].exists());
        assert!(!pack_dir.exists());

        // Loose post files in a shared site folder move into a new subfolder without renaming `site_dir`.
        let site_dir = dir.path().join("Instagram");
        fs::create_dir_all(&site_dir).unwrap();
        let loose1 = site_dir.join("post 1.jpg");
        let loose2 = site_dir.join("post 2.jpg");
        let bystander = site_dir.join("other.jpg");
        fs::write(&loose1, b"1").unwrap();
        fs::write(&loose2, b"2").unwrap();
        fs::write(&bystander, b"keep").unwrap();

        let moved =
            move_files_into_new_subfolder(&site_dir, "Renamed Post", &[loose1, loose2], false)
                .unwrap();
        assert_eq!(
            moved,
            [
                site_dir.join("Renamed Post").join("post 1.jpg"),
                site_dir.join("Renamed Post").join("post 2.jpg"),
            ]
        );
        assert!(moved[0].exists() && moved[1].exists());
        assert!(
            bystander.exists(),
            "shared parent and bystander stay intact"
        );
    }
}
