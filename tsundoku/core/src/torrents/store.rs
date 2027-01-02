//! The torrents in `tsundoku.db` (`torrents`), so they come back after a restart, and each torrent's metadata in the
//! data folder's `torrents\`, one `<ID>.torrent` file each (its v1 hash, else its v2 hash), so its download never asks
//! peers for it again, with its resume data beside it once it ran (`<ID>.resume`), so it goes on without its files
//! checked again.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rusqlite::types::{FromSql, FromSqlResult, ToSql, ToSqlOutput, ValueRef};
use rusqlite::{Connection, Row, params};

use super::{Entry, Origin, TorrentError, TorrentState};
use crate::atomic_file::write_atomically;
use crate::database::Database;
use crate::downloads::DownloadError;

/// The columns `load` reads, in `entry_of`'s order.
const COLUMNS: &str = "id, v1_hash, v2_hash, link, name, state, problem, files, private, folder, rule, added_at, \
    origin, trackers, download_folder, done, downloaded, uploaded, queued_at, finished_at, history_id, start_when_read, \
    seeding_time, seed_past_target, move_to, moving_then, extracted_to, extracted_paths, archives_unpacked, \
    cleanup_pending, archives_cleaned, custom_name, original_name";

pub(crate) struct TorrentStore {
    database: Arc<Database>,
    /// Where each torrent's metadata is kept.
    folder: PathBuf,
}

impl TorrentStore {
    pub fn new(database: Arc<Database>, folder: PathBuf) -> Self {
        Self { database, folder }
    }

    /// Every torrent, oldest first. One whose file list was being read comes back to be read again, and one that was
    /// running comes back stopped.
    pub fn load(&self) -> Result<Vec<Entry>, DownloadError> {
        let connection = self.database.lock();
        let mut statement = connection
            .prepare(&format!("SELECT {COLUMNS} FROM torrents ORDER BY id"))
            .map_err(storage_error)?;
        let rows = statement.query_map([], entry_of).map_err(storage_error)?;
        rows.map(|row| row.map_err(storage_error)).collect()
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

    /// Saves everything about a torrent but its link, when it was added and where it came from: its hashes too, since a
    /// magnet link may name one of a hybrid torrent's two.
    pub fn update(&self, entry: &Entry) -> Result<(), DownloadError> {
        self.database
            .lock()
            .execute(
                "UPDATE torrents SET name = ?2, state = ?3, problem = ?4, files = ?5, private = ?6, folder = ?7,
                    rule = ?8, v1_hash = ?9, v2_hash = ?10, trackers = ?11, download_folder = ?12, done = ?13,
                    downloaded = ?14, uploaded = ?15, queued_at = ?16, finished_at = ?17, history_id = ?18,
                    start_when_read = ?19, seeding_time = ?20, seed_past_target = ?21, move_to = ?22,
                    moving_then = ?23, extracted_to = ?24, extracted_paths = ?25, archives_unpacked = ?26,
                    cleanup_pending = ?27, archives_cleaned = ?28, custom_name = ?29, original_name = ?30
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
                    to_json(&entry.trackers),
                    entry.download_folder,
                    entry.done as i64,
                    entry.downloaded as i64,
                    entry.uploaded as i64,
                    entry.queued_at,
                    entry.finished_at,
                    entry.history_id,
                    entry.start_when_read,
                    entry.seeding_ms as i64,
                    entry.seed_past_target,
                    entry.move_to,
                    entry.moving_then.map(state_name),
                    entry.extracted_to,
                    to_json(&entry.extracted_paths),
                    entry.archives_unpacked,
                    entry.cleanup_pending,
                    entry.archives_cleaned,
                    entry.custom_name,
                    entry.original_name,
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

    /// The folder each torrent's files are kept in: the data folder's `torrents\`.
    pub fn folder(&self) -> &Path {
        &self.folder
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

    /// Keeps what the engine said of a torrent when it last ran, by its ID, replacing it whole or not at all.
    pub fn keep_resume_data(&self, hash: &str, bytes: &[u8]) -> io::Result<()> {
        write_atomically(&self.resume_file(hash), bytes)
    }

    /// A torrent's resume data, when it's kept.
    pub fn resume_data(&self, hash: &str) -> Option<Vec<u8>> {
        fs::read(self.resume_file(hash)).ok()
    }

    /// Deletes a torrent's resume data, if it's kept.
    pub fn forget_resume_data(&self, hash: &str) {
        let _ = fs::remove_file(self.resume_file(hash));
    }

    fn resume_file(&self, hash: &str) -> PathBuf {
        self.folder.join(format!("{hash}.resume"))
    }
}

/// A torrent from its row, read as `COLUMNS` lists them.
fn entry_of(row: &Row<'_>) -> rusqlite::Result<Entry> {
    let link: Option<String> = row.get(3)?;
    let state: String = row.get(5)?;
    let files = row
        .get::<_, Option<String>>(7)?
        .and_then(|json| serde_json::from_str(&json).ok());
    let mut problem = row
        .get::<_, Option<String>>(6)?
        .and_then(|json| serde_json::from_str(&json).ok());
    let download_folder: Option<String> = row.get(14)?;
    let move_to: Option<String> = row.get(24)?;
    // What a torrent whose files move to another folder of its own goes back to once they're there.
    let moving_then = row
        .get::<_, Option<String>>(25)?
        .and_then(|name| match name.as_str() {
            "waiting" => Some(TorrentState::Waiting),
            "stopped" => Some(TorrentState::Stopped),
            "seeding" => Some(TorrentState::Seeding),
            "finished" => Some(TorrentState::Finished),
            "attention" => Some(TorrentState::NeedsAttention),
            _ => None,
        });
    // A torrent whose details can't be read back (from a newer version, say) is read again when it can be.
    let state = match state.as_str() {
        "ready" if files.is_some() => TorrentState::Ready,
        // A tracker's refusal stopped it until 0.5.1; it's only a warning now, so it goes on.
        "attention"
            if files.is_some()
                && download_folder.is_some()
                && matches!(problem, Some(TorrentError::TrackerRefused { .. })) =>
        {
            problem = None;
            TorrentState::Waiting
        }
        "attention" if problem.is_some() => TorrentState::NeedsAttention,
        "waiting" if files.is_some() && download_folder.is_some() => TorrentState::Waiting,
        // Downloading when the app closed: it goes on, first in line (it has no `queued_at`).
        "downloading" if files.is_some() && download_folder.is_some() => TorrentState::Waiting,
        "stopped" if files.is_some() && download_folder.is_some() => TorrentState::Stopped,
        "finished" if files.is_some() && download_folder.is_some() => TorrentState::Finished,
        // Seeding when the app closed: it seeds again.
        "seeding" if files.is_some() && download_folder.is_some() => TorrentState::Seeding,
        // Moving when the app closed: it moves on.
        "moving" if files.is_some() && download_folder.is_some() && move_to.is_some() => {
            TorrentState::Moving
        }
        "missing" if files.is_some() && download_folder.is_some() && problem.is_some() => {
            TorrentState::FilesMissing
        }
        _ if link.is_some() => TorrentState::GettingFileList,
        _ => TorrentState::NeedsAttention,
    };
    let bytes = |index: usize| -> rusqlite::Result<u64> {
        Ok(u64::try_from(row.get::<_, i64>(index)?).unwrap_or(0))
    };
    Ok(Entry {
        id: row.get(0)?,
        v1: row.get(1)?,
        v2: row.get(2)?,
        link,
        name: row.get(4)?,
        custom_name: row.get(31)?,
        original_name: row.get(32)?,
        state,
        problem,
        files,
        private: row.get(8)?,
        folder: row.get(9)?,
        rule_id: row.get(10)?,
        added_at: row.get(11)?,
        origin: row.get(12)?,
        trackers: row
            .get::<_, Option<String>>(13)?
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default(),
        download_folder,
        done: bytes(15)?,
        downloaded: bytes(16)?,
        uploaded: bytes(17)?,
        queued_at: row.get(18)?,
        finished_at: row.get(19)?,
        history_id: row.get(20)?,
        start_when_read: row.get(21)?,
        skip_duplicate: false,
        seeding_ms: bytes(22)?,
        seed_past_target: row.get(23)?,
        move_to,
        moving_then,
        extracted_to: row.get(26)?,
        extracted_paths: row
            .get::<_, Option<String>>(27)?
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default(),
        archives_unpacked: row.get(28)?,
        cleanup_pending: row.get(29)?,
        archives_cleaned: row.get(30)?,
    })
}

fn insert_into(connection: &Connection, entry: &Entry) -> Result<i64, DownloadError> {
    connection
        .query_row(
            "INSERT INTO torrents
                (id, v1_hash, v2_hash, link, name, state, problem, files, private, folder, rule, added_at, origin,
                trackers, download_folder, done, downloaded, uploaded, queued_at, finished_at, history_id,
                start_when_read, seeding_time, seed_past_target, move_to, moving_then, extracted_to, extracted_paths,
                archives_unpacked, cleanup_pending, archives_cleaned, custom_name, original_name)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22,
                ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33)
            RETURNING id",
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
                to_json(&entry.trackers),
                entry.download_folder,
                entry.done as i64,
                entry.downloaded as i64,
                entry.uploaded as i64,
                entry.queued_at,
                entry.finished_at,
                entry.history_id,
                entry.start_when_read,
                entry.seeding_ms as i64,
                entry.seed_past_target,
                entry.move_to,
                entry.moving_then.map(state_name),
                entry.extracted_to,
                to_json(&entry.extracted_paths),
                entry.archives_unpacked,
                entry.cleanup_pending,
                entry.archives_cleaned,
                entry.custom_name,
                entry.original_name,
            ],
            |row| row.get(0),
        )
        .map_err(storage_error)
}

/// How a torrent's state is saved: one whose file list is being read as such, so it's read again after a restart;
/// one checking or downloading as "downloading", which comes back stopped; one seeding as such, which seeds again; one
/// moving as such, which moves on; one whose files went missing as "missing".
fn state_name(state: TorrentState) -> &'static str {
    match state {
        TorrentState::GettingFileList => "reading",
        TorrentState::Ready => "ready",
        TorrentState::Waiting => "waiting",
        TorrentState::Checking | TorrentState::Downloading => "downloading",
        TorrentState::Stopped => "stopped",
        TorrentState::Seeding => "seeding",
        TorrentState::Moving => "moving",
        TorrentState::Finished => "finished",
        TorrentState::FilesMissing => "missing",
        TorrentState::NeedsAttention => "attention",
    }
}

/// Where a torrent came from, in the `origin` column: 0 added in the window, 1 copied, 2 a .torrent file, 3 sent by
/// the clipboard shortcut (which a version before 0.2.58 reads as added), 4 a .torrent file saved in the folder
/// Settings → Torrents names (0.2.67; read as added before), 5 a magnet link or a .torrent file Windows opened with
/// Tsundoku (0.2.68), 6 handed over by the browser extension (0.2.109).
impl ToSql for Origin {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::from(match self {
            Self::Added => 0_i64,
            Self::Copied => 1,
            Self::File => 2,
            Self::Sent => 3,
            Self::Folder => 4,
            Self::Opened => 5,
            Self::Browser => 6,
        }))
    }
}

impl FromSql for Origin {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        Ok(match i64::column_result(value)? {
            1 => Self::Copied,
            2 => Self::File,
            3 => Self::Sent,
            4 => Self::Folder,
            5 => Self::Opened,
            6 => Self::Browser,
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
