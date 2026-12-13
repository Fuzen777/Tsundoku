//! JDownloader-style named download packages: each package has a name, a base folder, and a resolved destination
//! folder (`<base_folder>\<sanitized name>` when `subfolder_by_name` is set, or `<base_folder>` itself). A package is
//! active while at least one link in Pending or item in Downloads references it, then becomes an inactive recent
//! package in SQLite history that can be resurrected cleanly by name or from Recent Packages.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::database::Database;
use crate::rules::safe_folder_name;
use crate::settings::SettingsStore;

/// A named download package stored in `tsundoku.db` (`packages`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Package {
    #[ts(type = "number")]
    pub id: i64,
    pub name: String,
    /// Resolved folder path where items in this package save.
    pub folder: String,
    /// User-picked base folder before appending the optional sanitized package name subfolder.
    pub base_folder: String,
    pub subfolder_by_name: bool,
    #[ts(type = "number")]
    pub created_at: i64,
    #[ts(type = "number")]
    pub last_used_at: i64,
}

/// Active packages (currently referenced in Pending or Downloads) and inactive past packages ordered most recent first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PackagesOverview {
    pub active: Vec<Package>,
    pub inactive: Vec<Package>,
}

/// Outcome returned when editing an existing package's name or destination.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PackageEditSummary {
    pub package: Package,
    pub updated_pending: u32,
    pub updated_queue: u32,
    pub skipped_running: u32,
    pub moved_done: u32,
    pub missing_done: u32,
    pub failed_done: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum PackageError {
    #[error("enter a name for the package")]
    EmptyName,
    #[error("choose a folder for the package")]
    EmptyFolder,
    #[error("that package no longer exists")]
    NotFound,
    #[error("couldn't save package: {detail}")]
    Storage { detail: String },
}

/// Normalizes `base_folder` against `default_download_folder` and computes `(resolved_folder, resolved_base_folder)`.
pub fn resolve_package_folder(
    base_folder: &str,
    name: &str,
    subfolder_by_name: bool,
    default_download_folder: &Path,
) -> Result<(String, String), PackageError> {
    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        return Err(PackageError::EmptyName);
    }

    let trimmed_base = base_folder.trim();
    let base_path: PathBuf = if trimmed_base.is_empty() {
        default_download_folder.to_path_buf()
    } else {
        let candidate = Path::new(trimmed_base);
        if candidate.is_absolute() {
            candidate.to_path_buf()
        } else {
            default_download_folder.join(candidate)
        }
    };
    let normalized_base = normalize_folder_display(&base_path);
    if normalized_base.is_empty() {
        return Err(PackageError::EmptyFolder);
    }

    let resolved = if subfolder_by_name {
        let safe = safe_folder_name(trimmed_name, "Package");
        Path::new(&normalized_base).join(safe).display().to_string()
    } else {
        normalized_base.clone()
    };
    Ok((resolved, normalized_base))
}

fn normalize_folder_display(path: &Path) -> String {
    let raw = path.display().to_string();
    let trimmed = raw.trim_end_matches(['\\', '/']);
    // Preserve Windows drive root (`C:\`) or bare slash root (`/`).
    if trimmed.ends_with(':') {
        format!("{trimmed}\\")
    } else if trimmed.is_empty() && !raw.is_empty() {
        raw
    } else {
        trimmed.to_owned()
    }
}

/// Persists and queries download packages in `tsundoku.db`.
pub struct PackageStore {
    database: Arc<Database>,
    settings: Arc<SettingsStore>,
}

impl PackageStore {
    pub fn new(database: Arc<Database>, settings: Arc<SettingsStore>) -> Self {
        Self { database, settings }
    }

    /// Returns all active packages (referenced by Pending or Downloads) and inactive recent packages, newest first.
    pub fn overview(&self) -> Result<PackagesOverview, PackageError> {
        let connection = self.database.lock();
        let mut statement = connection
            .prepare(
                "SELECT
                    p.id,
                    p.name,
                    p.folder,
                    p.base_folder,
                    p.subfolder_by_name,
                    p.created_at,
                    p.last_used_at,
                    EXISTS (SELECT 1 FROM pending_links pl WHERE pl.package_id = p.id)
                        OR EXISTS (SELECT 1 FROM queue_items qi WHERE qi.package_id = p.id) AS is_active
                FROM packages p
                ORDER BY p.last_used_at DESC, p.id DESC",
            )
            .map_err(storage_error)?;
        let rows = statement
            .query_map([], |row| {
                let package = row_to_package(row)?;
                let active: bool = row.get(7)?;
                Ok((package, active))
            })
            .map_err(storage_error)?;
        let mut overview = PackagesOverview::default();
        for row in rows {
            let (package, active) = row.map_err(storage_error)?;
            if active {
                overview.active.push(package);
            } else {
                overview.inactive.push(package);
            }
        }
        Ok(overview)
    }

    pub fn get(&self, id: i64) -> Result<Option<Package>, PackageError> {
        let connection = self.database.lock();
        connection
            .query_row(
                "SELECT id, name, folder, base_folder, subfolder_by_name, created_at, last_used_at
                FROM packages WHERE id = ?1",
                [id],
                row_to_package,
            )
            .optional()
            .map_err(storage_error)
    }

    /// Creates a new package, or resurrects a matching inactive past package (`resurrect_id` or case-insensitive name).
    pub fn create_or_resurrect(
        &self,
        name: &str,
        base_folder: &str,
        subfolder_by_name: bool,
        resurrect_id: Option<i64>,
    ) -> Result<Package, PackageError> {
        let trimmed_name = name.trim();
        let default_folder = self.settings.get().downloads.resolved_folder();
        let (folder, resolved_base) = resolve_package_folder(
            base_folder,
            trimmed_name,
            subfolder_by_name,
            &default_folder,
        )?;
        let now = seconds_since_epoch();

        let connection = self.database.lock();
        let target_inactive_id: Option<i64> = if let Some(id) = resurrect_id {
            connection
                .query_row(
                    "SELECT p.id FROM packages p
                    WHERE p.id = ?1
                      AND NOT EXISTS (SELECT 1 FROM pending_links pl WHERE pl.package_id = p.id)
                      AND NOT EXISTS (SELECT 1 FROM queue_items qi WHERE qi.package_id = p.id)",
                    [id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(storage_error)?
        } else {
            connection
                .query_row(
                    "SELECT p.id FROM packages p
                    WHERE LOWER(p.name) = LOWER(?1)
                      AND NOT EXISTS (SELECT 1 FROM pending_links pl WHERE pl.package_id = p.id)
                      AND NOT EXISTS (SELECT 1 FROM queue_items qi WHERE qi.package_id = p.id)
                    ORDER BY p.last_used_at DESC, p.id DESC
                    LIMIT 1",
                    [trimmed_name],
                    |row| row.get(0),
                )
                .optional()
                .map_err(storage_error)?
        };

        if let Some(id) = target_inactive_id {
            connection
                .execute(
                    "UPDATE packages
                    SET name = ?2, folder = ?3, base_folder = ?4, subfolder_by_name = ?5, last_used_at = ?6
                    WHERE id = ?1",
                    params![
                        id,
                        trimmed_name,
                        folder,
                        resolved_base,
                        subfolder_by_name,
                        now
                    ],
                )
                .map_err(storage_error)?;
            return connection
                .query_row(
                    "SELECT id, name, folder, base_folder, subfolder_by_name, created_at, last_used_at
                    FROM packages WHERE id = ?1",
                    [id],
                    row_to_package,
                )
                .map_err(storage_error);
        }

        connection
            .query_row(
                "INSERT INTO packages (name, folder, base_folder, subfolder_by_name, created_at, last_used_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                RETURNING id, name, folder, base_folder, subfolder_by_name, created_at, last_used_at",
                params![
                    trimmed_name,
                    folder,
                    resolved_base,
                    subfolder_by_name,
                    now,
                    now
                ],
                row_to_package,
            )
            .map_err(storage_error)
    }

    /// Updates an existing package's name and destination; returns `(updated_package, folder_changed)`.
    pub fn update(
        &self,
        id: i64,
        name: &str,
        base_folder: &str,
        subfolder_by_name: bool,
    ) -> Result<(Package, bool), PackageError> {
        let trimmed_name = name.trim();
        let default_folder = self.settings.get().downloads.resolved_folder();
        let (folder, resolved_base) = resolve_package_folder(
            base_folder,
            trimmed_name,
            subfolder_by_name,
            &default_folder,
        )?;
        let now = seconds_since_epoch();

        let connection = self.database.lock();
        let old_folder: String = connection
            .query_row("SELECT folder FROM packages WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()
            .map_err(storage_error)?
            .ok_or(PackageError::NotFound)?;

        let folder_changed = !old_folder.eq_ignore_ascii_case(&folder);
        let updated = connection
            .query_row(
                "UPDATE packages
                SET name = ?2, folder = ?3, base_folder = ?4, subfolder_by_name = ?5, last_used_at = ?6
                WHERE id = ?1
                RETURNING id, name, folder, base_folder, subfolder_by_name, created_at, last_used_at",
                params![
                    id,
                    trimmed_name,
                    folder,
                    resolved_base,
                    subfolder_by_name,
                    now
                ],
                row_to_package,
            )
            .map_err(storage_error)?;
        Ok((updated, folder_changed))
    }

    /// Marks an existing package as recently used (for sorting active & recent lists).
    pub fn touch(&self, id: i64) -> Result<(), PackageError> {
        let now = seconds_since_epoch();
        let changed = self
            .database
            .lock()
            .execute(
                "UPDATE packages SET last_used_at = ?2 WHERE id = ?1",
                params![id, now],
            )
            .map_err(storage_error)?;
        if changed == 0 {
            return Err(PackageError::NotFound);
        }
        Ok(())
    }
}

fn row_to_package(row: &rusqlite::Row<'_>) -> rusqlite::Result<Package> {
    Ok(Package {
        id: row.get(0)?,
        name: row.get(1)?,
        folder: row.get(2)?,
        base_folder: row.get(3)?,
        subfolder_by_name: row.get(4)?,
        created_at: row.get(5)?,
        last_used_at: row.get(6)?,
    })
}

fn storage_error(error: rusqlite::Error) -> PackageError {
    PackageError::Storage {
        detail: error.to_string(),
    }
}

fn seconds_since_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SettingsStore;
    use tempfile::TempDir;

    fn test_store() -> (TempDir, Arc<Database>, PackageStore) {
        let folder = TempDir::new().unwrap();
        let database = Arc::new(Database::open_in_memory().unwrap());
        let settings = Arc::new(SettingsStore::open(folder.path().join("settings.json")).unwrap());
        let store = PackageStore::new(Arc::clone(&database), settings);
        (folder, database, store)
    }

    #[test]
    fn resolves_subfolder_sanitized_or_direct() {
        let default = Path::new(r"D:\Downloads");
        let (folder, base) =
            resolve_package_folder(r"D:\Media\", "  Anime: Season 1?  ", true, default).unwrap();
        assert_eq!(base, r"D:\Media");
        assert_eq!(folder, r"D:\Media\Anime_ Season 1_");

        let (direct, direct_base) = resolve_package_folder("", "My Pack", false, default).unwrap();
        assert_eq!(direct_base, r"D:\Downloads");
        assert_eq!(direct, r"D:\Downloads");

        let (drive_root, drive_base) =
            resolve_package_folder(r"E:\", "Pack", true, default).unwrap();
        assert_eq!(drive_base, r"E:\");
        assert_eq!(drive_root, r"E:\Pack");
    }

    #[test]
    fn active_vs_inactive_and_case_insensitive_resurrection() {
        let (_folder, database, store) = test_store();
        let created = store
            .create_or_resurrect("My Pack", r"D:\First", true, None)
            .unwrap();
        assert_eq!(created.folder, r"D:\First\My Pack");

        // No pending/queue references -> inactive.
        let overview = store.overview().unwrap();
        assert!(overview.active.is_empty());
        assert_eq!(overview.inactive.len(), 1);
        assert_eq!(overview.inactive[0].id, created.id);

        // Creating again with matching case-insensitive name resurrects the inactive row in place.
        let resurrected = store
            .create_or_resurrect("my pack", r"D:\Second", true, None)
            .unwrap();
        assert_eq!(resurrected.id, created.id);
        assert_eq!(resurrected.name, "my pack");
        assert_eq!(resurrected.folder, r"D:\Second\my pack");

        // Attach to a pending link -> becomes active.
        database
            .lock()
            .execute(
                "INSERT INTO pending_links (link, state, added_at, package_id) VALUES (?1, 'waiting', 1, ?2)",
                params!["https://example.com/1", created.id],
            )
            .unwrap();
        let overview = store.overview().unwrap();
        assert_eq!(overview.active.len(), 1);
        assert!(overview.inactive.is_empty());

        // While active, creating a second package with the same name creates a new row rather than mutating the active one.
        let separate = store
            .create_or_resurrect("My Pack", r"D:\Third", true, None)
            .unwrap();
        assert_ne!(separate.id, created.id);
    }

    #[test]
    fn update_reports_folder_changes_case_insensitively() {
        let (_folder, _db, store) = test_store();
        let created = store
            .create_or_resurrect("Alpha", r"D:\Base", true, None)
            .unwrap();

        let (same_path, changed) = store.update(created.id, "alpha", r"d:\base", true).unwrap();
        assert!(!changed);
        assert_eq!(same_path.name, "alpha");

        let (renamed, changed) = store.update(created.id, "Beta", r"D:\Base", true).unwrap();
        assert!(changed);
        assert_eq!(renamed.folder, r"D:\Base\Beta");
    }
}
