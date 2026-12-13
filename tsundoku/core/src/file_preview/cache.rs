//! Bounded preview cache on disk (`<data>/preview-cache/`), keyed by strict SHA-256 + extension tokens.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use sha2::{Digest, Sha256};

use crate::sync::lock;

/// Maximum disk budget for `<data>/preview-cache/` (512 MiB).
const MAX_CACHE_BYTES: u64 = 512 * 1024 * 1024;

pub struct PreviewCache {
    folder: PathBuf,
    write_lock: Mutex<()>,
}

impl PreviewCache {
    pub fn new(folder: PathBuf) -> Self {
        let _ = fs::create_dir_all(&folder);
        cleanup_part_files(&folder);
        Self {
            folder,
            write_lock: Mutex::new(()),
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Strict validation ensuring `key` is a single safe `<hex>.<ext>` filename inside `preview-cache/`.
    pub fn is_valid_key(key: &str) -> bool {
        let Some((stem, ext)) = key.split_once('.') else {
            return false;
        };
        !stem.is_empty()
            && stem.len() <= 64
            && stem.bytes().all(|b| b.is_ascii_hexdigit())
            && !ext.is_empty()
            && ext.len() <= 8
            && ext.bytes().all(|b| b.is_ascii_alphanumeric())
    }

    /// Computes a deterministic cache key from `(source_path, modified, size, variant)` + output extension.
    pub fn key_for_file(path: &Path, variant: &str, ext: &str) -> String {
        let meta = fs::metadata(path).ok();
        let size = meta.as_ref().map_or(0, fs::Metadata::len);
        let modified = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        let mut hasher = Sha256::new();
        hasher.update(path.to_string_lossy().as_bytes());
        hasher.update(b"\n");
        hasher.update(size.to_le_bytes());
        hasher.update(modified.to_le_bytes());
        hasher.update(variant.as_bytes());
        let digest = hasher.finalize();
        let hex: String = digest[..16].iter().map(|b| format!("{b:02x}")).collect();
        format!("{hex}.{ext}")
    }

    pub fn key_for_bytes(tag: &str, ext: &str) -> String {
        let digest = Sha256::digest(tag.as_bytes());
        let hex: String = digest[..16].iter().map(|b| format!("{b:02x}")).collect();
        format!("{hex}.{ext}")
    }

    pub fn path_for(&self, key: &str) -> Option<PathBuf> {
        Self::is_valid_key(key).then(|| self.folder.join(key))
    }

    pub fn existing(&self, key: &str) -> Option<PathBuf> {
        let path = self.path_for(key)?;
        path.is_file().then_some(path)
    }

    pub fn write_bytes(&self, key: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
        let Some(final_path) = self.path_for(key) else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid cache key",
            ));
        };
        let _guard = lock(&self.write_lock);
        fs::create_dir_all(&self.folder)?;
        let part = final_path.with_extension("part");
        let write_result = (|| -> std::io::Result<()> {
            let mut file = File::create(&part)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            fs::rename(&part, &final_path)?;
            Ok(())
        })();
        if write_result.is_err() {
            let _ = fs::remove_file(&part);
            return write_result.map(|()| final_path);
        }
        self.prune_if_needed();
        Ok(final_path)
    }

    pub fn commit_part(&self, part: &Path, key: &str) -> std::io::Result<PathBuf> {
        let Some(final_path) = self.path_for(key) else {
            let _ = fs::remove_file(part);
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid cache key",
            ));
        };
        let _guard = lock(&self.write_lock);
        fs::create_dir_all(&self.folder)?;
        if let Err(error) = fs::rename(part, &final_path) {
            let _ = fs::remove_file(part);
            return Err(error);
        }
        self.prune_if_needed();
        Ok(final_path)
    }

    pub fn prune_if_needed(&self) {
        prune_folder_to_budget(&self.folder, MAX_CACHE_BYTES);
    }
}

fn cleanup_part_files(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "part") {
            let _ = fs::remove_file(path);
        }
    }
}

fn prune_folder_to_budget(folder: &Path, budget: u64) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut items: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    let mut total = 0_u64;
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(meta) = entry.metadata()
            && meta.is_file()
        {
            let len = meta.len();
            total = total.saturating_add(len);
            let time = meta
                .accessed()
                .or_else(|_| meta.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            items.push((path, len, time));
        }
    }
    if total <= budget {
        return;
    }
    items.sort_by_key(|(_, _, time)| *time);
    for (path, len, _) in items {
        if total <= budget {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn validates_keys_and_prunes_oldest_entries() {
        assert!(PreviewCache::is_valid_key("0123abcd.mp4"));
        assert!(!PreviewCache::is_valid_key("../evil.mp4"));
        assert!(!PreviewCache::is_valid_key("bad/path.mp4"));
        assert!(!PreviewCache::is_valid_key("noext"));

        let temp = TempDir::new().unwrap();
        let cache = PreviewCache::new(temp.path().to_path_buf());
        let first = cache.write_bytes("aaaa0001.bin", &[1; 60]).unwrap();
        let second = cache.write_bytes("bbbb0002.bin", &[2; 60]).unwrap();
        assert!(first.is_file() && second.is_file());
        prune_folder_to_budget(temp.path(), 70);
        assert_eq!(
            usize::from(first.exists()) + usize::from(second.exists()),
            1
        );
    }
}
