//! The queue in `tsundoku.db` (`queue_items`), so it comes back after a restart.

use std::sync::Arc;

use rusqlite::params;

use super::{DownloadError, DownloadProgress, QueueItem, QueueState, Recovery};
use crate::database::Database;
use crate::passwords::Password;

pub(crate) struct QueueStore {
    database: Arc<Database>,
}

impl QueueStore {
    pub fn new(database: Arc<Database>) -> Self {
        Self { database }
    }

    /// Every item, in the queue's order: those Download Next moved, the latest moved first, then the rest oldest first.
    pub fn load(&self) -> Result<Vec<QueueItem>, DownloadError> {
        let connection = self.database.lock();
        let mut statement = connection
            .prepare(
                "SELECT id, video, preset, folder, state, overwrite, added_at, result, error, folder_chosen, file_name,
                    rule, password, source, folder_from, direct, previous_download, custom_name, original_title, package_id,
                    cookie_browser, cookie_profile, cookie_container, progress, mirrors, clip_range, exact_cut,
                    move_when_done
                FROM queue_items ORDER BY position, id",
            )
            .map_err(storage_error)?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, bool>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, Option<String>>(7)?,
                    row.get::<_, Option<String>>(8)?,
                    row.get::<_, bool>(9)?,
                    row.get::<_, Option<String>>(10)?,
                    row.get::<_, Option<String>>(11)?,
                    row.get::<_, Option<String>>(12)?,
                    row.get::<_, Option<String>>(13)?,
                    row.get::<_, Option<String>>(14)?,
                    row.get::<_, Option<String>>(15)?,
                    row.get::<_, Option<String>>(16)?,
                    row.get::<_, Option<String>>(17)?,
                    row.get::<_, Option<String>>(18)?,
                    row.get::<_, Option<i64>>(19)?,
                    row.get::<_, Option<String>>(20)?,
                    row.get::<_, Option<String>>(21)?,
                    row.get::<_, Option<String>>(22)?,
                    row.get::<_, Option<String>>(23)?,
                    row.get::<_, Option<String>>(24)?,
                    row.get::<_, Option<String>>(25)?,
                    row.get::<_, bool>(26)?,
                    row.get::<_, Option<String>>(27)?,
                ))
            })
            .map_err(storage_error)?;

        let mut items = Vec::new();
        for row in rows {
            let (
                id,
                video,
                preset,
                folder,
                state,
                overwrite,
                added_at,
                result,
                error,
                folder_chosen,
                file_name,
                rule_id,
                password,
                source,
                folder_from,
                direct,
                previous_download,
                custom_name,
                original_title,
                package_id,
                cookie_browser,
                cookie_profile,
                cookie_container,
                progress,
                mirrors,
                clip_range,
                exact_cut,
                move_when_done,
            ) = row.map_err(storage_error)?;
            // An item that can't be read (from a newer version, say) is skipped rather than blocking the queue.
            let (Ok(video), Ok(preset), Some(state)) = (
                serde_json::from_str(&video),
                serde_json::from_str(&preset),
                state_from_name(&state),
            ) else {
                continue;
            };
            let parsed_progress = match state {
                QueueState::Stopped | QueueState::Waiting | QueueState::Running => progress
                    .and_then(|json| serde_json::from_str::<DownloadProgress>(&json).ok())
                    .and_then(|snapshot| snapshot.paused_snapshot()),
                QueueState::Done | QueueState::Failed => None,
            };
            items.push(QueueItem {
                id,
                video,
                preset,
                folder,
                folder_chosen,
                rule_id,
                // What gave it its folder, when it can't be read, is only worked out again as the rules say now.
                folder_from: folder_from.and_then(|json| serde_json::from_str(&json).ok()),
                // A source that can't be read only leaves the download on its own.
                source: source.and_then(|json| serde_json::from_str(&json).ok()),
                file_name,
                custom_name,
                original_title,
                state,
                overwrite,
                added_at,
                result: result.and_then(|json| serde_json::from_str(&json).ok()),
                error: error.and_then(|json| serde_json::from_str(&json).ok()),
                progress: parsed_progress,
                hold: None,
                recovery: Recovery::default(),
                caught_links: Vec::new(),
                unpack_files: None,
                password: password.and_then(Password::new),
                archive_password: None,
                direct: direct.and_then(|json| serde_json::from_str(&json).ok()),
                previous_download: previous_download
                    .and_then(|json| serde_json::from_str(&json).ok()),
                package_id,
                cookie_source: crate::browsers::CookieSource::from_sql_parts(
                    cookie_browser,
                    cookie_profile,
                    cookie_container,
                ),
                mirrors: mirrors
                    .and_then(|json| serde_json::from_str(&json).ok())
                    .unwrap_or_default(),
                clip_range: clip_range.and_then(|json| serde_json::from_str(&json).ok()),
                exact_cut,
                move_when_done: move_when_done.and_then(|json| serde_json::from_str(&json).ok()),
            });
        }
        Ok(items)
    }

    /// Adds an item and returns its ID. The `id` given is ignored.
    pub fn insert(&self, item: &QueueItem) -> Result<i64, DownloadError> {
        self.insert_row(item, None)
    }

    /// Undo for Clear Finished: puts back an item `take` deleted, with its ID and at the position `take` gave.
    pub fn restore(&self, item: &QueueItem, position: i64) -> Result<(), DownloadError> {
        self.insert_row(item, Some(position)).map(|_| ())
    }

    /// A new item gets a new ID at position 0; one put back keeps its ID and its position.
    fn insert_row(&self, item: &QueueItem, put_back_at: Option<i64>) -> Result<i64, DownloadError> {
        let (cookie_browser, cookie_profile, cookie_container) =
            crate::browsers::CookieSource::to_sql_parts(item.cookie_source.as_ref());
        let connection = self.database.lock();
        connection
            .query_row(
                "INSERT INTO queue_items
                    (id, video, preset, folder, state, overwrite, added_at, result, error, position, folder_chosen,
                    file_name, rule, password, source, folder_from, direct, previous_download, custom_name, original_title,
                    package_id, cookie_browser, cookie_profile, cookie_container, progress, mirrors, clip_range, exact_cut,
                    move_when_done)
                VALUES (?9, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29) RETURNING id",
                params![
                    to_json(&item.video),
                    to_json(&item.preset),
                    item.folder,
                    state_name(item.state),
                    item.overwrite,
                    item.added_at,
                    item.result.as_ref().map(to_json),
                    item.error.as_ref().map(to_json),
                    put_back_at.map(|_| item.id),
                    put_back_at.unwrap_or(0),
                    item.folder_chosen,
                    item.file_name,
                    item.rule_id,
                    item.password.as_ref().map(Password::reveal),
                    item.source.as_ref().map(to_json),
                    item.folder_from.as_ref().map(to_json),
                    item.direct.as_ref().map(to_json),
                    item.previous_download.as_ref().map(to_json),
                    item.custom_name,
                    item.original_title,
                    item.package_id,
                    cookie_browser,
                    cookie_profile,
                    cookie_container,
                    persisted_progress(item),
                    mirrors_json(&item.mirrors),
                    item.clip_range.as_ref().map(to_json),
                    item.exact_cut,
                    item.move_when_done.as_ref().map(to_json),
                ],
                |row| row.get(0),
            )
            .map_err(storage_error)
    }

    /// Saves an item's state, result, error, and any paused progress snapshot.
    pub fn update(&self, item: &QueueItem) -> Result<(), DownloadError> {
        let connection = self.database.lock();
        connection
            .execute(
                "UPDATE queue_items SET state = ?2, result = ?3, error = ?4, video = ?5, previous_download = ?6,
                    custom_name = ?7, original_title = ?8, progress = ?9, mirrors = ?10, direct = ?11, preset = ?12,
                    clip_range = ?13, exact_cut = ?14, move_when_done = ?15
                WHERE id = ?1",
                params![
                    item.id,
                    state_name(item.state),
                    item.result.as_ref().map(to_json),
                    item.error.as_ref().map(to_json),
                    // A link read through the check window takes its file's name once downloaded.
                    to_json(&item.video),
                    item.previous_download.as_ref().map(to_json),
                    item.custom_name,
                    item.original_title,
                    persisted_progress(item),
                    mirrors_json(&item.mirrors),
                    item.direct.as_ref().map(to_json),
                    to_json(&item.preset),
                    item.clip_range.as_ref().map(to_json),
                    item.exact_cut,
                    item.move_when_done.as_ref().map(to_json),
                ],
            )
            .map_err(storage_error)?;
        Ok(())
    }

    /// Saves the password an item's link opens with, or that it has none.
    pub fn set_password(&self, item: &QueueItem) -> Result<(), DownloadError> {
        self.database
            .lock()
            .execute(
                "UPDATE queue_items SET password = ?2 WHERE id = ?1",
                params![item.id, item.password.as_ref().map(Password::reveal)],
            )
            .map_err(storage_error)?;
        Ok(())
    }

    /// Saves an item's folder, whether it was picked for it, what gave it otherwise, its package ID, the name a rule
    /// gives its file, and progress.
    pub fn set_folder(&self, item: &QueueItem) -> Result<(), DownloadError> {
        self.database
            .lock()
            .execute(
                "UPDATE queue_items SET folder = ?2, folder_chosen = ?3, folder_from = ?4, package_id = ?5, progress = ?6,
                    move_when_done = ?7, file_name = ?8 WHERE id = ?1",
                params![
                    item.id,
                    item.folder,
                    item.folder_chosen,
                    item.folder_from.as_ref().map(to_json),
                    item.package_id,
                    persisted_progress(item),
                    item.move_when_done.as_ref().map(to_json),
                    item.file_name,
                ],
            )
            .map_err(storage_error)?;
        Ok(())
    }

    /// Download Next: puts the item before every other. Items are added at position 0, and a moved one takes one less
    /// than the lowest, so the latest moved comes first.
    pub fn move_to_front(&self, id: i64) -> Result<(), DownloadError> {
        self.database
            .lock()
            .execute(
                "UPDATE queue_items SET position = (SELECT MIN(position) FROM queue_items) - 1 WHERE id = ?1",
                [id],
            )
            .map_err(storage_error)?;
        Ok(())
    }

    pub fn delete(&self, id: i64) -> Result<(), DownloadError> {
        self.database
            .lock()
            .execute("DELETE FROM queue_items WHERE id = ?1", [id])
            .map_err(storage_error)?;
        Ok(())
    }

    /// Deletes an item for Clear Finished, and returns its position in the queue's order for Undo (`restore`): 0
    /// when it was already gone.
    pub fn take(&self, id: i64) -> Result<i64, DownloadError> {
        use rusqlite::OptionalExtension;
        let position: Option<i64> = self
            .database
            .lock()
            .query_row(
                "DELETE FROM queue_items WHERE id = ?1 RETURNING position",
                [id],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage_error)?;
        Ok(position.unwrap_or(0))
    }

    #[cfg(test)]
    pub fn state_of(&self, id: i64) -> Option<QueueState> {
        use rusqlite::OptionalExtension;
        let connection = self.database.lock();
        let name: Option<String> = connection
            .query_row("SELECT state FROM queue_items WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()
            .ok()?;
        state_from_name(&name?)
    }
}

fn state_name(state: QueueState) -> &'static str {
    match state {
        QueueState::Waiting => "waiting",
        QueueState::Running => "running",
        QueueState::Stopped => "stopped",
        QueueState::Done => "done",
        QueueState::Failed => "failed",
    }
}

fn state_from_name(name: &str) -> Option<QueueState> {
    Some(match name {
        "waiting" => QueueState::Waiting,
        "running" => QueueState::Running,
        "stopped" => QueueState::Stopped,
        "done" => QueueState::Done,
        "failed" => QueueState::Failed,
        _ => return None,
    })
}

fn persisted_progress(item: &QueueItem) -> Option<String> {
    match item.state {
        QueueState::Stopped | QueueState::Waiting | QueueState::Running => item
            .progress
            .as_ref()
            .and_then(DownloadProgress::paused_snapshot)
            .map(|snapshot| to_json(&snapshot)),
        QueueState::Done | QueueState::Failed => None,
    }
}

fn mirrors_json(mirrors: &[crate::mirrors::MirrorEntry]) -> Option<String> {
    (!mirrors.is_empty()).then(|| to_json(&mirrors))
}

fn to_json(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).expect("queue values always serialize to JSON")
}

fn storage_error(error: rusqlite::Error) -> DownloadError {
    DownloadError::Storage {
        detail: error.to_string(),
    }
}
