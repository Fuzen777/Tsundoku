//! The watched sources and their items in `tsundoku.db` (`watched_sources`, `watched_items`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::picture::SourcePicture;
use super::schedule::{self, CheckTimes};
use super::{ItemKey, NewItemsStart, WatchedError, WatchedTickChange};
use crate::browsers::{CookieAttribution, CookieSource};
use crate::database::Database;
use crate::listing::ListingKind;
use crate::metadata::{PreviewError, VideoInfo};
use crate::rules::RuleUnpacking;
use crate::settings::SourceScheduleOverride;

/// Editable fields written to `watched_sources` in one update.
pub(super) struct StoredChoices {
    pub custom_name: Option<String>,
    pub folder: Option<String>,
    pub preset_id: Option<String>,
    pub new_items_start: Option<NewItemsStart>,
    pub unpack: Option<RuleUnpacking>,
    pub cookie_source: Option<Option<CookieSource>>,
    pub schedule_override: Option<Option<SourceScheduleOverride>>,
}

/// Where an item of a source stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ItemState {
    /// Found by a check and waiting on the source's card.
    New,
    /// Behind a plan the account didn't support when checked; kept apart from `New` and `Skipped` so confirming new
    /// items never forces it into `Skipped`, and unlocked automatically if a later check sees it open.
    Locked,
    /// Left out of a download, or skipped: listed apart, and never new again.
    Skipped,
    /// Sent to the queue.
    Queued,
    /// Known without being shown: downloaded or queued before the source was added, or older than what was asked for
    /// when it was.
    Seen,
}

impl ItemState {
    fn name(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Locked => "locked",
            Self::Skipped => "skipped",
            Self::Queued => "queued",
            Self::Seen => "seen",
        }
    }

    /// A state this version doesn't know (from a newer one) is taken as seen, so the item never shows as new again.
    fn from_name(name: &str) -> Self {
        match name {
            "new" => Self::New,
            "locked" => Self::Locked,
            "skipped" => Self::Skipped,
            "queued" => Self::Queued,
            _ => Self::Seen,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct StoredSource {
    pub id: i64,
    pub url: String,
    pub kind: ListingKind,
    pub name: String,
    pub custom_name: Option<String>,
    pub site_name: String,
    pub thumbnail_url: Option<String>,
    pub picture: Option<SourcePicture>,
    pub folder: Option<String>,
    pub preset_id: Option<String>,
    pub new_items_start: Option<NewItemsStart>,
    pub unpack: Option<RuleUnpacking>,
    pub added_at: i64,
    pub last_checked_at: Option<i64>,
    pub last_error: Option<PreviewError>,
    pub disabled: bool,
    pub pinned: bool,
    pub cookie_source: Option<CookieSource>,
    pub resolved_cookies: Option<CookieAttribution>,
    pub schedule_override: Option<SourceScheduleOverride>,
    /// When a check last found something.
    pub last_found_at: Option<i64>,
    /// When a check last worked.
    pub last_worked_at: Option<i64>,
    /// When it was last woken up by hand.
    pub woken_at: Option<i64>,
}

impl StoredSource {
    pub fn check_times(&self) -> CheckTimes {
        CheckTimes {
            last_checked_at: self.last_checked_at,
            woken_at: self.woken_at,
        }
    }

    /// Since when it has found nothing: its last find or waking up, else when it was followed.
    pub fn quiet_since(&self) -> i64 {
        self.last_found_at
            .max(self.woken_at)
            .map_or(self.added_at, |at| at.max(self.added_at))
    }

    /// Whether it found nothing for `after_days`. A source with its own check schedule never is.
    pub fn is_dormant(&self, after_days: Option<u32>) -> bool {
        self.schedule_override.is_none()
            && schedule::is_dormant(after_days, self.quiet_since(), self.last_worked_at)
    }

    /// The name shown for the source: the custom name if set, else the site's name.
    pub fn shown_name(&self) -> &str {
        self.custom_name.as_deref().unwrap_or(&self.name)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct StoredItem {
    pub video: VideoInfo,
    pub approximate_date: Option<String>,
    pub state: ItemState,
    pub first_seen_at: i64,
    /// Its place among the items a check or the adding found at once: 0 for the first listed. Saved below every item
    /// the source has, so the latest find comes first.
    pub position: i64,
    /// Manual picker tick override (`NULL` = follow default, `Some(true)` = Selected, `Some(false)` = Discarded).
    pub picked: Option<bool>,
}

pub(super) struct WatchedStore {
    database: Arc<Database>,
}

const SOURCE_COLUMNS: &str = "id, url, kind, name, site_name, thumbnail_url, folder, preset, added_at, last_checked_at, last_error, picture, new_items_start, unpack, custom_name, disabled, cookie_browser, cookie_profile, cookie_container, pinned, resolved_cookies, schedule, last_found_at, last_worked_at, woken_at";

impl WatchedStore {
    pub fn new(database: Arc<Database>) -> Self {
        Self { database }
    }

    /// Every source, in the order added.
    pub fn sources(&self) -> Result<Vec<StoredSource>, WatchedError> {
        let connection = self.database.lock();
        let mut statement = connection
            .prepare(&format!(
                "SELECT {SOURCE_COLUMNS} FROM watched_sources ORDER BY id"
            ))
            .map_err(storage_error)?;
        let rows = statement
            .query_map([], source_from_row)
            .map_err(storage_error)?;
        rows.collect::<Result<_, _>>().map_err(storage_error)
    }

    /// Every source's address, with its channel's handle when it's a YouTube channel followed by its ID, which its videos
    /// tell.
    pub fn addresses(&self) -> Result<Vec<(String, Option<String>)>, WatchedError> {
        let connection = self.database.lock();
        let mut statement = connection
            .prepare(
                "SELECT s.url, CASE WHEN s.url LIKE '%youtube.com/channel/%' THEN
                    (SELECT json_extract(i.video, '$.account') FROM watched_items i
                    WHERE i.source = s.id AND json_extract(i.video, '$.account') IS NOT NULL LIMIT 1) END
                FROM watched_sources s",
            )
            .map_err(storage_error)?;
        let rows = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(storage_error)?;
        rows.collect::<Result<_, _>>().map_err(storage_error)
    }

    pub fn source(&self, id: i64) -> Result<Option<StoredSource>, WatchedError> {
        let connection = self.database.lock();
        connection
            .query_row(
                &format!("SELECT {SOURCE_COLUMNS} FROM watched_sources WHERE id = ?1"),
                [id],
                source_from_row,
            )
            .optional()
            .map_err(storage_error)
    }

    pub fn find_by_url(&self, url: &str) -> Result<Option<i64>, WatchedError> {
        let connection = self.database.lock();
        connection
            .query_row(
                "SELECT id FROM watched_sources WHERE url = ?1 ORDER BY id LIMIT 1",
                [url],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage_error)
    }

    pub fn find_by_url_and_source(
        &self,
        url: &str,
        cookie_source: Option<&CookieSource>,
    ) -> Result<Option<i64>, WatchedError> {
        let (browser, profile, container) = CookieSource::to_sql_parts(cookie_source);
        let connection = self.database.lock();
        connection
            .query_row(
                "SELECT id FROM watched_sources
                WHERE url = ?1
                  AND COALESCE(cookie_browser, '') = COALESCE(?2, '')
                  AND COALESCE(cookie_profile, '') = COALESCE(?3, '')
                  AND COALESCE(cookie_container, '') = COALESCE(?4, '')",
                params![url, browser, profile, container],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage_error)
    }

    pub fn source_by_url_and_source(
        &self,
        url: &str,
        cookie_source: Option<&CookieSource>,
    ) -> Result<Option<StoredSource>, WatchedError> {
        let normalized = cookie_source.cloned().and_then(CookieSource::normalized);
        let (browser, profile, container) = CookieSource::to_sql_parts(normalized.as_ref());
        let connection = self.database.lock();
        connection
            .query_row(
                &format!(
                    "SELECT {SOURCE_COLUMNS} FROM watched_sources
                    WHERE url = ?1
                      AND COALESCE(cookie_browser, '') = COALESCE(?2, '')
                      AND COALESCE(cookie_profile, '') = COALESCE(?3, '')
                      AND COALESCE(cookie_container, '') = COALESCE(?4, '')"
                ),
                params![url, browser, profile, container],
                source_from_row,
            )
            .optional()
            .map_err(storage_error)
    }

    /// The Unpack Archives of the source whose listing's page is `url` (and optional `cookie_source`), or `None`
    /// when it has none or no source matches.
    pub fn unpacking_of_in(
        &self,
        url: &str,
        cookie_source: Option<&CookieSource>,
    ) -> Result<Option<RuleUnpacking>, WatchedError> {
        let normalized = cookie_source.cloned().and_then(CookieSource::normalized);
        let connection = self.database.lock();
        let exact: Option<Option<String>> = if normalized.is_some() {
            let (browser, profile, container) = CookieSource::to_sql_parts(normalized.as_ref());
            connection
                .query_row(
                    "SELECT unpack FROM watched_sources
                    WHERE url = ?1
                      AND COALESCE(cookie_browser, '') = COALESCE(?2, '')
                      AND COALESCE(cookie_profile, '') = COALESCE(?3, '')
                      AND COALESCE(cookie_container, '') = COALESCE(?4, '')",
                    params![url, browser, profile, container],
                    |row| row.get(0),
                )
                .optional()
                .map_err(storage_error)?
        } else {
            None
        };
        let name: Option<Option<String>> = match exact {
            Some(found) => Some(found),
            None => connection
                .query_row(
                    "SELECT unpack FROM watched_sources WHERE url = ?1 ORDER BY id LIMIT 1",
                    [url],
                    |row| row.get(0),
                )
                .optional()
                .map_err(storage_error)?,
        };
        Ok(name.flatten().as_deref().and_then(unpacking_from_name))
    }

    /// A source's items, latest found first, each find in the listing's order.
    pub fn items(&self, source: i64) -> Result<Vec<StoredItem>, WatchedError> {
        let connection = self.database.lock();
        let mut statement = connection
            .prepare(
                "SELECT video, approximate_date, state, first_seen_at, position, picked FROM watched_items
                WHERE source = ?1 ORDER BY position",
            )
            .map_err(storage_error)?;
        let rows = statement
            .query_map([source], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                ))
            })
            .map_err(storage_error)?;
        let mut items = Vec::new();
        for row in rows {
            let (video, approximate_date, state, first_seen_at, position, picked) =
                row.map_err(storage_error)?;
            // An item whose video can't be read back (from a newer version) is left out.
            let Some(video) = from_json::<VideoInfo>(&video) else {
                continue;
            };
            items.push(StoredItem {
                video,
                approximate_date,
                state: ItemState::from_name(&state),
                first_seen_at,
                position,
                picked: picked.map(|value| value != 0),
            });
        }
        Ok(items)
    }

    /// One stored item of `source` for previewing a folder template, preferring unlocked items first and wrapping
    /// `index` around the total count (`(video, effective_index, total)`). Uses a single-row SQLite query so typing
    /// in Save In never deserializes thousands of rows.
    pub fn sample_item(
        &self,
        source: i64,
        index: u32,
    ) -> Result<Option<(VideoInfo, u32, u32)>, WatchedError> {
        let total = {
            let connection = self.database.lock();
            let count: i64 = connection
                .query_row(
                    "SELECT COUNT(*) FROM watched_items WHERE source = ?1",
                    [source],
                    |row| row.get(0),
                )
                .map_err(storage_error)?;
            u32::try_from(count.max(0)).unwrap_or(u32::MAX)
        };
        if total == 0 {
            return Ok(None);
        }
        let effective = index % total;
        let json: Option<String> = {
            let connection = self.database.lock();
            connection
                .query_row(
                    "SELECT video FROM watched_items
                    WHERE source = ?1
                    ORDER BY CASE WHEN state = 'locked' THEN 1 ELSE 0 END, position
                    LIMIT 1 OFFSET ?2",
                    params![source, i64::from(effective)],
                    |row| row.get(0),
                )
                .optional()
                .map_err(storage_error)?
        };
        if let Some(video) = json.as_deref().and_then(from_json::<VideoInfo>) {
            return Ok(Some((video, effective, total)));
        }
        let mut items = self.items(source)?;
        if items.is_empty() {
            return Ok(None);
        }
        items.sort_by_key(|item| (item.state == ItemState::Locked, item.position));
        let count = u32::try_from(items.len()).unwrap_or(u32::MAX);
        let fallback_index = index % count;
        Ok(items
            .into_iter()
            .nth(fallback_index as usize)
            .map(|item| (item.video, fallback_index, count)))
    }

    /// How many items of each source the history has, by source ID; a source with none is left out. The history's
    /// tables are in the same database, and a video counts as the history view counts it: with a download.
    pub fn downloaded_counts(&self) -> Result<HashMap<i64, u32>, WatchedError> {
        let connection = self.database.lock();
        let mut statement = connection
            .prepare(
                "SELECT w.source, COUNT(*) FROM watched_items w
                WHERE EXISTS (SELECT 1 FROM videos v JOIN downloads d ON d.video = v.id
                    WHERE v.site = w.site AND v.video_id = w.item_id)
                GROUP BY w.source",
            )
            .map_err(storage_error)?;
        let rows = statement
            .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, u32>(1)?)))
            .map_err(storage_error)?;
        rows.collect::<Result<_, _>>().map_err(storage_error)
    }

    /// Saves a new source with its first items, in one transaction. Its ID.
    pub fn insert_source(
        &self,
        source: &StoredSource,
        items: &[StoredItem],
    ) -> Result<i64, WatchedError> {
        let (cookie_browser, cookie_profile, cookie_container) =
            CookieSource::to_sql_parts(source.cookie_source.as_ref());
        let mut connection = self.database.lock();
        let transaction = connection.transaction().map_err(storage_error)?;
        transaction
            .execute(
                "INSERT INTO watched_sources (url, kind, name, custom_name, site_name, thumbnail_url, folder, preset,
                    added_at, last_checked_at, last_error, new_items_start, unpack, cookie_browser, cookie_profile,
                    cookie_container, resolved_cookies, schedule, last_worked_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, NULL, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
                params![
                    source.url,
                    kind_name(source.kind),
                    source.name,
                    source.custom_name,
                    source.site_name,
                    source.thumbnail_url,
                    source.folder,
                    source.preset_id,
                    source.added_at,
                    source.last_checked_at,
                    source.new_items_start.map(NewItemsStart::name),
                    source.unpack.map(unpacking_name),
                    cookie_browser,
                    cookie_profile,
                    cookie_container,
                    source.resolved_cookies.as_ref().map(to_json),
                    source.schedule_override.as_ref().map(to_json),
                    source.last_worked_at,
                ],
            )
            .map_err(storage_error)?;
        let id = transaction.last_insert_rowid();
        insert_items_into(&transaction, id, items)?;
        transaction.commit().map_err(storage_error)?;
        Ok(id)
    }

    /// Saves the new items a check found, with the source's name and picture as the listing has them now.
    pub fn insert_items(
        &self,
        source: i64,
        items: &[StoredItem],
        name: &str,
        thumbnail_url: Option<&str>,
    ) -> Result<(), WatchedError> {
        let mut connection = self.database.lock();
        let transaction = connection.transaction().map_err(storage_error)?;
        insert_items_into(&transaction, source, items)?;
        transaction
            .execute(
                "UPDATE watched_sources SET name = ?2, thumbnail_url = COALESCE(?3, thumbnail_url) WHERE id = ?1",
                params![source, name, thumbnail_url],
            )
            .map_err(storage_error)?;
        transaction.commit().map_err(storage_error)
    }

    /// Gives the source's items the pictures a check read for them, where they had none
    /// (`VideoInfo::take_missing_pictures`). Items the source doesn't have are passed over.
    pub fn add_pictures(&self, source: i64, read: &[&VideoInfo]) -> Result<(), WatchedError> {
        let mut connection = self.database.lock();
        let transaction = connection.transaction().map_err(storage_error)?;
        for video in read {
            let kept: Option<String> = transaction
                .query_row(
                    "SELECT video FROM watched_items WHERE source = ?1 AND site = ?2 AND item_id = ?3",
                    params![source, video.site, video.video_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(storage_error)?;
            let Some(mut kept) = kept.and_then(|json| from_json::<VideoInfo>(&json)) else {
                continue;
            };
            if !kept.take_missing_pictures(video) {
                continue;
            }
            transaction
                .execute(
                    "UPDATE watched_items SET video = ?4 WHERE source = ?1 AND site = ?2 AND item_id = ?3",
                    params![source, video.site, video.video_id, to_json(&kept)],
                )
                .map_err(storage_error)?;
        }
        transaction.commit().map_err(storage_error)
    }

    /// Records that a check found something, which keeps the source from going dormant and wakes a dormant one.
    pub fn set_found(&self, source: i64, at: i64) -> Result<(), WatchedError> {
        self.set_moment(source, "last_found_at", at)
    }

    /// Records that the source was woken up by hand.
    pub fn set_woken(&self, source: i64, at: i64) -> Result<(), WatchedError> {
        self.set_moment(source, "woken_at", at)
    }

    fn set_moment(&self, source: i64, column: &str, at: i64) -> Result<(), WatchedError> {
        let changed = self
            .database
            .lock()
            .execute(
                &format!("UPDATE watched_sources SET {column} = ?2 WHERE id = ?1"),
                params![source, at],
            )
            .map_err(storage_error)?;
        if changed == 0 {
            return Err(WatchedError::NotFound);
        }
        Ok(())
    }

    /// Records that a check waits, and what for: it hasn't been made, so when the last one was stays.
    pub fn set_waiting(&self, source: i64, error: &PreviewError) -> Result<(), WatchedError> {
        self.database
            .lock()
            .execute(
                "UPDATE watched_sources SET last_error = ?2 WHERE id = ?1",
                params![source, to_json(error)],
            )
            .map_err(storage_error)?;
        Ok(())
    }

    /// Records a check: when, and its error or none.
    pub fn set_checked(
        &self,
        source: i64,
        at: i64,
        error: Option<&PreviewError>,
    ) -> Result<(), WatchedError> {
        let connection = self.database.lock();
        connection
            .execute(
                "UPDATE watched_sources SET last_checked_at = ?2, last_error = ?3,
                    last_worked_at = CASE WHEN ?3 IS NULL THEN ?2 ELSE last_worked_at END
                WHERE id = ?1",
                params![source, at, error.map(to_json)],
            )
            .map_err(storage_error)?;
        Ok(())
    }

    pub(super) fn set_choices(
        &self,
        source: i64,
        choices: StoredChoices,
    ) -> Result<(), WatchedError> {
        let StoredChoices {
            custom_name,
            folder,
            preset_id,
            new_items_start,
            unpack,
            cookie_source,
            schedule_override,
        } = choices;
        let connection = self.database.lock();
        let changed = match cookie_source {
            Some(next_source) => {
                let (browser, profile, container) =
                    CookieSource::to_sql_parts(next_source.as_ref());
                connection.execute(
                    "UPDATE watched_sources
                    SET custom_name = ?2, folder = ?3, preset = ?4, new_items_start = ?5, unpack = ?6,
                        cookie_browser = ?7, cookie_profile = ?8, cookie_container = ?9
                    WHERE id = ?1",
                    params![
                        source,
                        custom_name,
                        folder,
                        preset_id,
                        new_items_start.map(NewItemsStart::name),
                        unpack.map(unpacking_name),
                        browser,
                        profile,
                        container,
                    ],
                )
            }
            None => connection.execute(
                "UPDATE watched_sources SET custom_name = ?2, folder = ?3, preset = ?4, new_items_start = ?5, unpack = ?6 WHERE id = ?1",
                params![
                    source,
                    custom_name,
                    folder,
                    preset_id,
                    new_items_start.map(NewItemsStart::name),
                    unpack.map(unpacking_name),
                ],
            ),
        }
        .map_err(storage_error)?;
        if changed == 0 {
            return Err(WatchedError::NotFound);
        }
        if let Some(next_schedule) = schedule_override {
            connection
                .execute(
                    "UPDATE watched_sources SET schedule = ?2 WHERE id = ?1",
                    params![source, next_schedule.as_ref().map(to_json)],
                )
                .map_err(storage_error)?;
        }
        Ok(())
    }

    /// Updates only a watched source's per-source schedule override (`NULL` = Follow Global).
    pub fn set_schedule_override(
        &self,
        id: i64,
        schedule_override: Option<SourceScheduleOverride>,
    ) -> Result<(), WatchedError> {
        let connection = self.database.lock();
        let updated = connection
            .execute(
                "UPDATE watched_sources SET schedule = ?2 WHERE id = ?1",
                params![id, schedule_override.as_ref().map(to_json)],
            )
            .map_err(storage_error)?;
        if updated == 0 {
            return Err(WatchedError::NotFound);
        }
        Ok(())
    }

    pub fn set_cookie_source(
        &self,
        source: i64,
        cookie_source: Option<&CookieSource>,
    ) -> Result<(), WatchedError> {
        let (browser, profile, container) = CookieSource::to_sql_parts(cookie_source);
        let changed = self
            .database
            .lock()
            .execute(
                "UPDATE watched_sources
                SET cookie_browser = ?2, cookie_profile = ?3, cookie_container = ?4, resolved_cookies = NULL
                WHERE id = ?1",
                params![source, browser, profile, container],
            )
            .map_err(storage_error)?;
        if changed == 0 {
            return Err(WatchedError::NotFound);
        }
        Ok(())
    }

    pub fn set_resolved_cookies(
        &self,
        source: i64,
        resolved: Option<&CookieAttribution>,
    ) -> Result<(), WatchedError> {
        self.database
            .lock()
            .execute(
                "UPDATE watched_sources SET resolved_cookies = ?2 WHERE id = ?1",
                params![source, resolved.map(to_json)],
            )
            .map_err(storage_error)?;
        Ok(())
    }

    /// Sets the picture picked for a source, or none for its listing's.
    pub fn set_picture(
        &self,
        source: i64,
        picture: Option<&SourcePicture>,
    ) -> Result<(), WatchedError> {
        let connection = self.database.lock();
        let changed = connection
            .execute(
                "UPDATE watched_sources SET picture = ?2 WHERE id = ?1",
                params![source, picture.map(to_json)],
            )
            .map_err(storage_error)?;
        if changed == 0 {
            return Err(WatchedError::NotFound);
        }
        Ok(())
    }

    /// The files of the pictures picked for the sources.
    pub fn picture_files(&self) -> Result<HashSet<String>, WatchedError> {
        Ok(self
            .sources()?
            .into_iter()
            .filter_map(|source| source.picture)
            .map(|picture| picture.file)
            .collect())
    }

    /// Updates stored items' `video` JSON, `approximate_date` (when newly present), and optionally `state` in one
    /// transaction (e.g. when a previously locked post opens up on a later check).
    pub fn refresh_items(
        &self,
        source: i64,
        updates: &[(VideoInfo, Option<String>, Option<ItemState>)],
    ) -> Result<(), WatchedError> {
        if updates.is_empty() {
            return Ok(());
        }
        let mut connection = self.database.lock();
        let transaction = connection.transaction().map_err(storage_error)?;
        for (video, approximate_date, state) in updates {
            let video_json = to_json(video);
            if let Some(state) = state {
                transaction
                    .execute(
                        "UPDATE watched_items
                        SET video = ?4, approximate_date = COALESCE(?5, approximate_date), state = ?6, picked = NULL
                        WHERE source = ?1 AND site = ?2 AND item_id = ?3",
                        params![
                            source,
                            video.site,
                            video.video_id,
                            video_json,
                            approximate_date,
                            state.name(),
                        ],
                    )
                    .map_err(storage_error)?;
            } else {
                transaction
                    .execute(
                        "UPDATE watched_items
                        SET video = ?4, approximate_date = COALESCE(?5, approximate_date)
                        WHERE source = ?1 AND site = ?2 AND item_id = ?3",
                        params![
                            source,
                            video.site,
                            video.video_id,
                            video_json,
                            approximate_date,
                        ],
                    )
                    .map_err(storage_error)?;
            }
        }
        transaction.commit().map_err(storage_error)
    }

    pub fn set_state(
        &self,
        source: i64,
        keys: &[ItemKey],
        state: ItemState,
    ) -> Result<(), WatchedError> {
        let mut connection = self.database.lock();
        let transaction = connection.transaction().map_err(storage_error)?;
        for key in keys {
            transaction
                .execute(
                    "UPDATE watched_items SET state = ?4, picked = NULL WHERE source = ?1 AND site = ?2 AND item_id = ?3",
                    params![source, key.site, key.video_id, state.name()],
                )
                .map_err(storage_error)?;
        }
        transaction.commit().map_err(storage_error)
    }

    /// Saves manual picker tick overrides for items in `state`, syncing matching `(site, item_id)` rows across all
    /// sources holding that item in the same state bucket.
    pub fn set_picked(
        &self,
        state: ItemState,
        changes: &[WatchedTickChange],
    ) -> Result<(), WatchedError> {
        if changes.is_empty() {
            return Ok(());
        }
        let mut connection = self.database.lock();
        let transaction = connection.transaction().map_err(storage_error)?;
        for change in changes {
            transaction
                .execute(
                    "UPDATE watched_items SET picked = ?4 WHERE state = ?1 AND site = ?2 AND item_id = ?3",
                    params![
                        state.name(),
                        change.key.site,
                        change.key.video_id,
                        change.picked.map(i64::from),
                    ],
                )
                .map_err(storage_error)?;
        }
        transaction.commit().map_err(storage_error)
    }

    /// Enables or disables a watched source (`watched_sources.disabled`).
    pub fn set_disabled(&self, id: i64, disabled: bool) -> Result<(), WatchedError> {
        let connection = self.database.lock();
        let updated = connection
            .execute(
                "UPDATE watched_sources SET disabled = ?2 WHERE id = ?1",
                params![id, i64::from(disabled)],
            )
            .map_err(storage_error)?;
        if updated == 0 {
            return Err(WatchedError::NotFound);
        }
        Ok(())
    }

    /// Pins or unpins a watched source (`watched_sources.pinned`).
    pub fn set_pinned(&self, id: i64, pinned: bool) -> Result<(), WatchedError> {
        let connection = self.database.lock();
        let updated = connection
            .execute(
                "UPDATE watched_sources SET pinned = ?2 WHERE id = ?1",
                params![id, i64::from(pinned)],
            )
            .map_err(storage_error)?;
        if updated == 0 {
            return Err(WatchedError::NotFound);
        }
        Ok(())
    }

    /// Forgets a source and its items.
    pub fn delete_source(&self, source: i64) -> Result<(), WatchedError> {
        let connection = self.database.lock();
        let deleted = connection
            .execute("DELETE FROM watched_sources WHERE id = ?1", [source])
            .map_err(storage_error)?;
        if deleted == 0 {
            return Err(WatchedError::NotFound);
        }
        Ok(())
    }
}

/// Saves items, leaving any the source already has as they are, placed above the items it has, in their order.
fn insert_items_into(
    connection: &Connection,
    source: i64,
    items: &[StoredItem],
) -> Result<(), WatchedError> {
    let lowest: i64 = connection
        .query_row(
            "SELECT COALESCE(MIN(position), 0) FROM watched_items WHERE source = ?1",
            [source],
            |row| row.get(0),
        )
        .map_err(storage_error)?;
    let first = lowest - i64::try_from(items.len()).unwrap_or(i64::MAX);
    for item in items {
        connection
            .execute(
                "INSERT OR IGNORE INTO watched_items
                    (source, site, item_id, video, approximate_date, state, first_seen_at, position)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    source,
                    item.video.site,
                    item.video.video_id,
                    to_json(&item.video),
                    item.approximate_date,
                    item.state.name(),
                    item.first_seen_at,
                    first + item.position,
                ],
            )
            .map_err(storage_error)?;
    }
    Ok(())
}

fn source_from_row(row: &Row<'_>) -> rusqlite::Result<StoredSource> {
    Ok(StoredSource {
        id: row.get(0)?,
        url: row.get(1)?,
        kind: kind_from_name(&row.get::<_, String>(2)?),
        name: row.get(3)?,
        site_name: row.get(4)?,
        thumbnail_url: row.get(5)?,
        folder: row.get(6)?,
        preset_id: row.get(7)?,
        added_at: row.get(8)?,
        last_checked_at: row.get(9)?,
        last_error: row
            .get::<_, Option<String>>(10)?
            .and_then(|json| from_json(&json)),
        // One that can't be read back (from a newer version) is left out: the listing's picture shows.
        picture: row
            .get::<_, Option<String>>(11)?
            .and_then(|json| from_json(&json)),
        new_items_start: row
            .get::<_, Option<String>>(12)?
            .as_deref()
            .and_then(NewItemsStart::from_name),
        unpack: row
            .get::<_, Option<String>>(13)?
            .as_deref()
            .and_then(unpacking_from_name),
        custom_name: row.get(14)?,
        disabled: row.get::<_, i64>(15)? != 0,
        cookie_source: CookieSource::from_sql_parts(row.get(16)?, row.get(17)?, row.get(18)?),
        pinned: row.get::<_, i64>(19)? != 0,
        resolved_cookies: row
            .get::<_, Option<String>>(20)?
            .and_then(|json| from_json(&json)),
        schedule_override: row
            .get::<_, Option<String>>(21)?
            .and_then(|json| from_json::<SourceScheduleOverride>(&json))
            .map(SourceScheduleOverride::checked),
        last_found_at: row.get(22)?,
        last_worked_at: row.get(23)?,
        woken_at: row.get(24)?,
    })
}

/// A source's Unpack Archives as `watched_sources.unpack` holds it.
fn unpacking_name(unpacking: RuleUnpacking) -> &'static str {
    match unpacking {
        RuleUnpacking::Off => "off",
        RuleUnpacking::Smart => "smart",
        RuleUnpacking::ArchiveFolder => "archiveFolder",
        RuleUnpacking::InPlace => "inPlace",
    }
}

/// `None` for a name this version doesn't know (from a newer one): the rules and Settings decide.
fn unpacking_from_name(name: &str) -> Option<RuleUnpacking> {
    match name {
        "off" => Some(RuleUnpacking::Off),
        "smart" => Some(RuleUnpacking::Smart),
        "archiveFolder" => Some(RuleUnpacking::ArchiveFolder),
        "inPlace" => Some(RuleUnpacking::InPlace),
        _ => None,
    }
}

fn kind_name(kind: ListingKind) -> &'static str {
    match kind {
        ListingKind::Channel => "channel",
        ListingKind::Playlist => "playlist",
        ListingKind::Account => "account",
    }
}

fn kind_from_name(name: &str) -> ListingKind {
    match name {
        "channel" => ListingKind::Channel,
        "account" => ListingKind::Account,
        _ => ListingKind::Playlist,
    }
}

fn to_json(value: &impl Serialize) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

fn from_json<T: DeserializeOwned>(json: &str) -> Option<T> {
    serde_json::from_str(json).ok()
}

fn storage_error(error: rusqlite::Error) -> WatchedError {
    WatchedError::Storage {
        detail: error.to_string(),
    }
}
