//! The torrents in `tsundoku.db` (`torrents`), so they come back after a restart, and each torrent's metadata in the
//! data folder's `torrents\`, one `<ID>.torrent` file each (its v1 hash, else its v2 hash), so its download never asks
//! peers for it again.

use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use rusqlite::types::{FromSql, FromSqlResult, ToSql, ToSqlOutput, ValueRef};
use rusqlite::{Connection, params};

use super::{Entry, Origin, TorrentState};
use crate::atomic_file::write_atomically;
use crate::database::Database;
use crate::downloads::DownloadError;

pub(crate) struct TorrentStore {
    database: Arc<Database>,
    /// Where each torrent's metadata is kept.
    folder: PathBuf,
}

impl TorrentStore {
    pub fn new(database: Arc<Database>, folder: PathBuf) -> Self {
        Self { database, folder }
    }

    /// Every torrent, oldest first. One whose file list was being read comes back to be read again.
    pub fn load(&self) -> Result<Vec<Entry>, DownloadError> {
        let connection = self.database.lock();
        let mut statement = connection
            .prepare(
                "SELECT id, v1_hash, v2_hash, link, name, state, problem, files, private, folder, rule, added_at,
                    origin
                FROM torrents ORDER BY id",
            )
            .map_err(storage_error)?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, Option<String>>(7)?,
                    row.get::<_, bool>(8)?,
                    row.get::<_, Option<String>>(9)?,
                    row.get::<_, Option<String>>(10)?,
                    row.get::<_, i64>(11)?,
                    row.get::<_, Origin>(12)?,
                ))
            })
            .map_err(storage_error)?;
        let mut entries = Vec::new();
        for row in rows {
            let (
                id,
                v1,
                v2,
                link,
                name,
                state,
                problem,
                files,
                private,
                folder,
                rule_id,
                added_at,
                origin,
            ) = row.map_err(storage_error)?;
            let files = files.and_then(|json| serde_json::from_str(&json).ok());
            let problem = problem.and_then(|json| serde_json::from_str(&json).ok());
            // A torrent whose details can't be read back (from a newer version, say) is read again when it can be.
            let state = match state.as_str() {
                "ready" if files.is_some() => TorrentState::Ready,
                "attention" if problem.is_some() => TorrentState::NeedsAttention,
                _ if link.is_some() => TorrentState::GettingFileList,
                _ => TorrentState::NeedsAttention,
            };
            entries.push(Entry {
                id,
                v1,
                v2,
                link,
                name,
                state,
                problem,
                files,
                private,
                folder,
                rule_id,
                added_at,
                origin,
            });
        }
        Ok(entries)
    }

    /// Adds a torrent and returns its ID: a new one when `id` is 0, else `id`, for Undo putting back a removed one.
    pub fn insert(&self, entry: &Entry) -> Result<i64, DownloadError> {
        insert_into(&self.database.lock(), entry)
    }

    /// Adds new torrents in one transaction and gives each its ID.
    pub fn insert_all(&self, entries: &mut [Entry]) -> Result<(), DownloadError> {
        if entries.is_empty() {
            return Ok(());
        }
        let mut connection = self.database.lock();
        let transaction = connection.transaction().map_err(storage_error)?;
        for entry in entries.iter_mut() {
            entry.id = insert_into(&transaction, entry)?;
        }
        transaction.commit().map_err(storage_error)
    }

    /// Saves everything about a torrent but its link and when it was added: its hashes too, since a magnet link may
    /// name one of a hybrid torrent's two.
    pub fn update(&self, entry: &Entry) -> Result<(), DownloadError> {
        self.database
            .lock()
            .execute(
                "UPDATE torrents SET name = ?2, state = ?3, problem = ?4, files = ?5, private = ?6, folder = ?7,
                    rule = ?8, v1_hash = ?9, v2_hash = ?10
                WHERE id = ?1",
                params![
                    entry.id,
                    entry.name,
                    state_name(entry.state),
                    entry.problem.as_ref().map(to_json),
                    entry.files.as_ref().map(to_json),
                    entry.private,
                    entry.folder,
                    entry.rule_id,
                    entry.v1,
                    entry.v2,
                ],
            )
            .map_err(storage_error)?;
        Ok(())
    }

    pub fn delete(&self, id: i64) -> Result<(), DownloadError> {
        self.database
            .lock()
            .execute("DELETE FROM torrents WHERE id = ?1", [id])
            .map_err(storage_error)?;
        Ok(())
    }

    /// Keeps a torrent's metadata, by its ID, replacing it whole or not at all.
    pub fn keep_metadata(&self, hash: &str, bytes: &[u8]) -> io::Result<()> {
        write_atomically(&self.metadata_file(hash), bytes)
    }

    /// A torrent's metadata, when it's kept.
    pub fn metadata(&self, hash: &str) -> Option<Vec<u8>> {
        fs::read(self.metadata_file(hash)).ok()
    }

    /// Deletes a torrent's metadata, if it's kept.
    pub fn forget_metadata(&self, hash: &str) {
        let _ = fs::remove_file(self.metadata_file(hash));
    }

    fn metadata_file(&self, hash: &str) -> PathBuf {
        self.folder.join(format!("{hash}.torrent"))
    }
}

fn insert_into(connection: &Connection, entry: &Entry) -> Result<i64, DownloadError> {
    connection
        .query_row(
            "INSERT INTO torrents
                (id, v1_hash, v2_hash, link, name, state, problem, files, private, folder, rule, added_at, origin)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13) RETURNING id",
            params![
                (entry.id != 0).then_some(entry.id),
                entry.v1,
                entry.v2,
                entry.link,
                entry.name,
                state_name(entry.state),
                entry.problem.as_ref().map(to_json),
                entry.files.as_ref().map(to_json),
                entry.private,
                entry.folder,
                entry.rule_id,
                entry.added_at,
                entry.origin,
            ],
            |row| row.get(0),
        )
        .map_err(storage_error)
}

/// A torrent whose file list is being read is saved as such, so it's read again after a restart.
fn state_name(state: TorrentState) -> &'static str {
    match state {
        TorrentState::GettingFileList => "reading",
        TorrentState::Ready => "ready",
        TorrentState::NeedsAttention => "attention",
    }
}

/// Where a torrent came from, in the `origin` column: 0 added in the window, 1 copied, 2 a .torrent file.
impl ToSql for Origin {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::from(match self {
            Self::Added => 0_i64,
            Self::Copied => 1,
            Self::File => 2,
        }))
    }
}

impl FromSql for Origin {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        Ok(match i64::column_result(value)? {
            1 => Self::Copied,
            2 => Self::File,
            _ => Self::Added,
        })
    }
}

fn to_json(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).expect("torrent values always serialize to JSON")
}

fn storage_error(error: rusqlite::Error) -> DownloadError {
    DownloadError::Storage {
        detail: error.to_string(),
    }
}
