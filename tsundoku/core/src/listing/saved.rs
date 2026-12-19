//! What a listing's picker loaded past its first items (Load More, Load New, Load All), kept in `tsundoku.db`
//! (`saved_listings`, `saved_listing_items`) with where its next items start, so opening the listing again goes on from
//! there instead of from its newest 50: an X account of thousands of posts takes hours to list, 15 minutes of waiting
//! at a time (`x_media`). The preview card reads the listing's newest items as always, then adds what was kept
//! (`with_saved`), unless the two don't meet anymore (`meets`). Kept for `KEEP_FOR` after the last load.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{ListedItem, Listing, ListingKind, ListingMore, ListingPace, MoreItems};
use crate::browsers::CookieAttribution;
use crate::database::Database;
use crate::history::HistoryError;
use crate::metadata::VideoInfo;
use crate::watched::ItemKey;

/// How long what a picker loaded is kept after its last load, in seconds: 30 days.
const KEEP_FOR: i64 = 30 * 24 * 60 * 60;

/// A listing without its items, as it's kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Header {
    kind: ListingKind,
    title: String,
    uploader: Option<String>,
    site_name: String,
    url: String,
    thumbnail_url: Option<String>,
    media_total: Option<u32>,
    pace: Option<ListingPace>,
    newest_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resolved_cookies: Option<CookieAttribution>,
}

impl From<&Listing> for Header {
    fn from(listing: &Listing) -> Self {
        Self {
            kind: listing.kind,
            title: listing.title.clone(),
            uploader: listing.uploader.clone(),
            site_name: listing.site_name.clone(),
            url: listing.url.clone(),
            thumbnail_url: listing.thumbnail_url.clone(),
            media_total: listing.media_total,
            pace: listing.pace,
            newest_only: listing.newest_only,
            resolved_cookies: listing.resolved_cookies.clone(),
        }
    }
}

/// Lightweight summary of a listing saved for a link waiting in Pending (`PendingLink.saved_listing`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PendingListingSummary {
    pub kind: ListingKind,
    pub title: String,
    pub site_name: String,
    pub thumbnail_url: Option<String>,
    pub item_count: u32,
    pub newest_only: bool,
    pub has_more: bool,
    pub total: Option<u32>,
    pub picked_count: Option<u32>,
}

/// Manual tick state of a Pending link's listing picker, stored in `pending_listings.ticks`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SavedTicks {
    pub listed: Vec<ItemKey>,
    pub selected: Vec<ItemKey>,
}

/// A Pending link's saved listing loaded from disk, freshly marked against History and Downloads.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SavedPendingListing {
    pub listing: Listing,
    pub skipped: Vec<ItemKey>,
    pub ticks: Option<SavedTicks>,
}

/// One item as it's kept: what the history and the queue have of it is asked again each time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedItem {
    video: VideoInfo,
    approximate_date: Option<String>,
}

/// The listings whose pickers loaded more, by their page (`ListingMore::link`).
pub struct SavedListings {
    database: Arc<Database>,
}

impl std::fmt::Debug for SavedListings {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SavedListings")
            .finish_non_exhaustive()
    }
}

impl SavedListings {
    /// Opens them, forgetting those not loaded for `KEEP_FOR`.
    pub fn new(database: Arc<Database>, now: i64) -> Self {
        let listings = Self { database };
        // Left for the next start if it fails: `load` never answers a listing kept too long.
        let _ = listings.database.lock().execute(
            "DELETE FROM saved_listings WHERE saved_at < ?1",
            [now - KEEP_FOR],
        );
        listings
    }

    /// Keeps a listing as the preview card shows it, before its picker loads more of it: what it is, its items, and
    /// where its next ones start. Items kept before stay.
    pub fn start(&self, link: &str, listing: &Listing, now: i64) -> Result<(), HistoryError> {
        let header = Header::from(listing);
        let mut connection = self.database.lock();
        let transaction = connection.transaction()?;
        transaction.execute(
            "INSERT INTO saved_listings (link, listing, more, total, saved_at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (link) DO UPDATE SET
                 listing = excluded.listing, more = excluded.more, total = excluded.total,
                 saved_at = excluded.saved_at",
            params![
                link,
                json(&header)?,
                listing.more.as_ref().map(json).transpose()?,
                listing.total,
                now
            ],
        )?;
        add_items(&transaction, link, &listing.items)?;
        transaction.commit()?;
        Ok(())
    }

    /// Adds a batch the picker loaded to a listing kept with `start`, with where its next items start now. Nothing
    /// is kept for a listing never started.
    pub fn add(&self, link: &str, batch: &MoreItems, now: i64) -> Result<(), HistoryError> {
        let mut connection = self.database.lock();
        let transaction = connection.transaction()?;
        let kept = transaction.execute(
            "UPDATE saved_listings SET more = ?2, total = coalesce(?3, total), saved_at = ?4 WHERE link = ?1",
            params![
                link,
                batch.more.as_ref().map(json).transpose()?,
                batch.total,
                now
            ],
        )?;
        if kept > 0 {
            add_items(&transaction, link, &batch.items)?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// The listing as it was kept: its items in the order they were listed, none marked, and where its next ones
    /// start. `None` when nothing is kept for it, or was kept too long ago, which is then forgotten.
    pub fn load(&self, link: &str, now: i64) -> Result<Option<Listing>, HistoryError> {
        let connection = self.database.lock();
        let row = connection
            .query_row(
                "SELECT listing, more, total, saved_at FROM saved_listings WHERE link = ?1",
                [link],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, Option<u32>>(2)?,
                        row.get::<_, i64>(3)?,
                    ))
                },
            )
            .optional()?;
        let Some((header, more, total, saved_at)) = row else {
            return Ok(None);
        };
        // One this version can't read (from a newer one) is as good as none.
        let header = serde_json::from_str::<Header>(&header).ok();
        let more = more.map(|more| serde_json::from_str::<ListingMore>(&more));
        let (Some(header), Ok(more)) = (header, more.transpose()) else {
            forget(&connection, link)?;
            return Ok(None);
        };
        if saved_at < now - KEEP_FOR {
            forget(&connection, link)?;
            return Ok(None);
        }
        let mut statement = connection
            .prepare("SELECT item FROM saved_listing_items WHERE link = ?1 ORDER BY id")?;
        let items = read_saved_items(&mut statement, [link], header.kind, &header.url)?;
        Ok(Some(listing_from_parts(header, items, more, total)))
    }

    /// Forgets what was kept for a listing.
    pub fn forget(&self, link: &str) -> Result<(), HistoryError> {
        forget(&self.database.lock(), link)
    }
}

/// Listings saved for links waiting in Pending (`pending_listings`, `pending_listing_items`): kept in full from page 1
/// onward, never auto-pruned while in Pending, and deleted once the link is processed or permanently removed.
pub struct PendingListings {
    database: Arc<Database>,
}

impl std::fmt::Debug for PendingListings {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PendingListings")
            .finish_non_exhaustive()
    }
}

impl PendingListings {
    pub fn new(database: Arc<Database>) -> Self {
        Self { database }
    }

    /// Saves a Pending link's listing from page 1 (or replaces it on Refresh, preserving any existing manual ticks).
    pub fn save(&self, pending_id: i64, listing: &Listing, now: i64) -> Result<(), HistoryError> {
        let header = Header::from(listing);
        let mut connection = self.database.lock();
        let transaction = connection.transaction()?;
        transaction.execute(
            "INSERT INTO pending_listings (pending_id, listing, more, total, item_count, saved_at)
             VALUES (?1, ?2, ?3, ?4, 0, ?5)
             ON CONFLICT (pending_id) DO UPDATE SET
                 listing = excluded.listing,
                 more = excluded.more,
                 total = excluded.total,
                 saved_at = excluded.saved_at",
            params![
                pending_id,
                json(&header)?,
                listing.more.as_ref().map(json).transpose()?,
                listing.total,
                now
            ],
        )?;
        transaction.execute(
            "DELETE FROM pending_listing_items WHERE pending_id = ?1",
            [pending_id],
        )?;
        add_pending_items(&transaction, pending_id, &listing.items)?;
        update_item_count(&transaction, pending_id)?;
        transaction.commit()?;
        Ok(())
    }

    /// Appends a batch loaded by Load More / Load New / Load All to a saved Pending listing.
    pub fn add_batch(
        &self,
        pending_id: i64,
        batch: &MoreItems,
        now: i64,
    ) -> Result<(), HistoryError> {
        let mut connection = self.database.lock();
        let transaction = connection.transaction()?;
        let kept = transaction.execute(
            "UPDATE pending_listings SET more = ?2, total = coalesce(?3, total), saved_at = ?4 WHERE pending_id = ?1",
            params![
                pending_id,
                batch.more.as_ref().map(json).transpose()?,
                batch.total,
                now
            ],
        )?;
        if kept > 0 {
            add_pending_items(&transaction, pending_id, &batch.items)?;
            update_item_count(&transaction, pending_id)?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Saves a channel's total once `count_more` discovers it.
    pub fn set_total(&self, pending_id: i64, total: u32) -> Result<(), HistoryError> {
        self.database.lock().execute(
            "UPDATE pending_listings SET total = coalesce(total, ?2) WHERE pending_id = ?1",
            params![pending_id, total],
        )?;
        Ok(())
    }

    /// Saves manual picker ticks and updates `picked_count` for the Pending row summary.
    pub fn save_ticks(&self, pending_id: i64, ticks: &SavedTicks) -> Result<(), HistoryError> {
        let picked_count = i64::try_from(ticks.selected.len()).unwrap_or(i64::MAX);
        self.database.lock().execute(
            "UPDATE pending_listings SET ticks = ?2, picked_count = ?3 WHERE pending_id = ?1",
            params![pending_id, json(ticks)?, picked_count],
        )?;
        Ok(())
    }

    /// Removes a cached Pending listing and its saved items (e.g. when its cookie container changes).
    pub fn remove(&self, pending_id: i64) -> Result<(), HistoryError> {
        let mut connection = self.database.lock();
        let transaction = connection.transaction()?;
        transaction.execute(
            "DELETE FROM pending_listing_items WHERE pending_id = ?1",
            [pending_id],
        )?;
        transaction.execute(
            "DELETE FROM pending_listings WHERE pending_id = ?1",
            [pending_id],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// Loads a saved Pending listing and its manual ticks without expiration.
    pub fn load(
        &self,
        pending_id: i64,
    ) -> Result<Option<(Listing, Option<SavedTicks>)>, HistoryError> {
        let connection = self.database.lock();
        let row = connection
            .query_row(
                "SELECT listing, more, total, ticks FROM pending_listings WHERE pending_id = ?1",
                [pending_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, Option<u32>>(2)?,
                        row.get::<_, Option<String>>(3)?,
                    ))
                },
            )
            .optional()?;
        let Some((header, more, total, ticks)) = row else {
            return Ok(None);
        };
        let header = serde_json::from_str::<Header>(&header).ok();
        let more = more.map(|more| serde_json::from_str::<ListingMore>(&more));
        let (Some(header), Ok(more)) = (header, more.transpose()) else {
            forget_pending(&connection, pending_id)?;
            return Ok(None);
        };
        let ticks = ticks.and_then(|raw| serde_json::from_str::<SavedTicks>(&raw).ok());
        let mut statement = connection
            .prepare("SELECT item FROM pending_listing_items WHERE pending_id = ?1 ORDER BY id")?;
        let items = read_saved_items(&mut statement, [pending_id], header.kind, &header.url)?;
        Ok(Some((
            listing_from_parts(header, items, more, total),
            ticks,
        )))
    }

    /// Lightweight summaries for every saved Pending listing, keyed by `pending_id`.
    pub fn summaries(&self) -> Result<HashMap<i64, PendingListingSummary>, HistoryError> {
        let connection = self.database.lock();
        let mut statement = connection.prepare(
            "SELECT pending_id, listing, more IS NOT NULL, total, item_count, picked_count
             FROM pending_listings",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, bool>(2)?,
                row.get::<_, Option<u32>>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, Option<i64>>(5)?,
            ))
        })?;
        let mut out = HashMap::new();
        for row in rows {
            let (pending_id, header_json, has_more, total, item_count, picked_count) = row?;
            let Ok(header) = serde_json::from_str::<Header>(&header_json) else {
                continue;
            };
            out.insert(
                pending_id,
                PendingListingSummary {
                    kind: header.kind,
                    title: header.title,
                    site_name: header.site_name,
                    thumbnail_url: header.thumbnail_url,
                    item_count: u32::try_from(item_count.max(0)).unwrap_or(u32::MAX),
                    newest_only: header.newest_only,
                    has_more,
                    total,
                    picked_count: picked_count.and_then(|count| u32::try_from(count).ok()),
                },
            );
        }
        Ok(out)
    }

    pub fn forget(&self, pending_id: i64) -> Result<(), HistoryError> {
        forget_pending(&self.database.lock(), pending_id)
    }

    /// Whether a Pending link already has a saved listing on disk.
    pub fn has(&self, pending_id: i64) -> Result<bool, HistoryError> {
        let found = self.database.lock().query_row(
            "SELECT EXISTS (SELECT 1 FROM pending_listings WHERE pending_id = ?1)",
            [pending_id],
            |row| row.get(0),
        )?;
        Ok(found)
    }

    pub fn forget_many(&self, pending_ids: &[i64]) -> Result<(), HistoryError> {
        if pending_ids.is_empty() {
            return Ok(());
        }
        let mut connection = self.database.lock();
        let transaction = connection.transaction()?;
        for &pending_id in pending_ids {
            forget_pending(&transaction, pending_id)?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Removes saved listings whose Pending link is gone (for example removed before quitting without Undo).
    pub fn prune_orphans(&self) -> Result<(), HistoryError> {
        self.database.lock().execute(
            "DELETE FROM pending_listings WHERE pending_id NOT IN (SELECT id FROM pending_links)",
            [],
        )?;
        Ok(())
    }

    /// Migrates any legacy `saved_listings` entries matching currently-waiting Pending links, then clears the old
    /// 30-day cache tables so processed or removed links never linger.
    pub fn adopt_legacy(&self, entries: &[(i64, &str)], now: i64) -> Result<(), HistoryError> {
        let mut connection = self.database.lock();
        let transaction = connection.transaction()?;
        for &(pending_id, raw_link) in entries {
            let already_saved = transaction
                .query_row(
                    "SELECT 1 FROM pending_listings WHERE pending_id = ?1",
                    [pending_id],
                    |_| Ok(()),
                )
                .optional()?
                .is_some();
            if already_saved {
                continue;
            }
            let mut candidates = Vec::new();
            if let Some(listing) = super::listing_link(raw_link) {
                candidates.push(listing.link);
            }
            if !candidates.iter().any(|candidate| candidate == raw_link) {
                candidates.push(raw_link.to_owned());
            }
            for candidate in candidates {
                let row = transaction
                    .query_row(
                        "SELECT listing, more, total, saved_at FROM saved_listings WHERE link = ?1",
                        [&candidate],
                        |row| {
                            Ok((
                                row.get::<_, String>(0)?,
                                row.get::<_, Option<String>>(1)?,
                                row.get::<_, Option<u32>>(2)?,
                                row.get::<_, i64>(3)?,
                            ))
                        },
                    )
                    .optional()?;
                let Some((header_json, more_json, total, saved_at)) = row else {
                    continue;
                };
                let Ok(header) = serde_json::from_str::<Header>(&header_json) else {
                    continue;
                };
                let more = more_json
                    .as_deref()
                    .map(serde_json::from_str::<ListingMore>)
                    .transpose();
                let Ok(more) = more else {
                    continue;
                };
                let mut statement = transaction
                    .prepare("SELECT item FROM saved_listing_items WHERE link = ?1 ORDER BY id")?;
                let items =
                    read_saved_items(&mut statement, [&candidate], header.kind, &header.url)?;
                drop(statement);
                transaction.execute(
                    "INSERT INTO pending_listings (pending_id, listing, more, total, item_count, saved_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        pending_id,
                        json(&header)?,
                        more.as_ref().map(json).transpose()?,
                        total,
                        i64::try_from(items.len()).unwrap_or(i64::MAX),
                        if saved_at > 0 { saved_at } else { now },
                    ],
                )?;
                add_pending_items(&transaction, pending_id, &items)?;
                update_item_count(&transaction, pending_id)?;
                break;
            }
        }
        transaction.execute("DELETE FROM saved_listings", [])?;
        transaction.commit()?;
        Ok(())
    }
}

fn listing_from_parts(
    header: Header,
    items: Vec<ListedItem>,
    more: Option<ListingMore>,
    total: Option<u32>,
) -> Listing {
    Listing {
        kind: header.kind,
        title: header.title,
        uploader: header.uploader,
        site_name: header.site_name,
        url: header.url,
        thumbnail_url: header.thumbnail_url,
        total,
        media_total: header.media_total,
        pace: header.pace,
        newest_only: header.newest_only,
        items,
        more,
        also_read: Vec::new(),
        resolved_cookies: header.resolved_cookies,
    }
}

fn read_saved_items<P: rusqlite::Params>(
    statement: &mut rusqlite::Statement<'_>,
    params: P,
    kind: ListingKind,
    url: &str,
) -> Result<Vec<ListedItem>, HistoryError> {
    let mut items = statement
        .query_map(params, |row| row.get::<_, String>(0))?
        .filter_map(|item| match item {
            Ok(item) => serde_json::from_str::<SavedItem>(&item).ok().map(Ok),
            Err(error) => Some(Err(error)),
        })
        .map(|item| {
            item.map(|item| ListedItem {
                video: item.video,
                approximate_date: item.approximate_date,
                last_download: None,
                in_queue: false,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    if kind == ListingKind::Account && !super::preserves_collection_order(url) {
        super::sort_newest_first(&mut items);
    }
    Ok(items)
}

fn forget_pending(connection: &Connection, pending_id: i64) -> Result<(), HistoryError> {
    connection.execute(
        "DELETE FROM pending_listings WHERE pending_id = ?1",
        [pending_id],
    )?;
    Ok(())
}

fn add_pending_items(
    connection: &Connection,
    pending_id: i64,
    items: &[ListedItem],
) -> Result<(), HistoryError> {
    let mut insert = connection.prepare(
        "INSERT OR IGNORE INTO pending_listing_items (pending_id, site, video_id, item)
         VALUES (?1, ?2, ?3, ?4)",
    )?;
    for item in items {
        let saved = SavedItem {
            video: item.video.clone(),
            approximate_date: item.approximate_date.clone(),
        };
        insert.execute(params![
            pending_id,
            item.video.site,
            item.video.video_id,
            json(&saved)?
        ])?;
    }
    Ok(())
}

fn update_item_count(connection: &Connection, pending_id: i64) -> Result<(), HistoryError> {
    connection.execute(
        "UPDATE pending_listings
         SET item_count = (SELECT count(*) FROM pending_listing_items WHERE pending_id = ?1)
         WHERE pending_id = ?1",
        [pending_id],
    )?;
    Ok(())
}

/// Merges a freshly fetched newest page (`fresh`) on top of a saved Pending listing (`saved`) without ever dropping
/// older saved items. Overlapping items take `fresh`'s updated metadata; when there is no gap (`meets`), the resume
/// cursor stays at `saved.more`, and when there is a gap (`!meets`), `more` moves to `fresh.more` so Load More can
/// bridge the gap while keeping older saved items below.
pub fn merge_refresh(mut fresh: Listing, saved: Listing) -> Listing {
    let overlap = meets(&fresh, &saved);
    let fresh_more = fresh.more.clone();
    let fresh_total = fresh.total;
    let older: Vec<ListedItem> = {
        let listed: HashSet<_> = fresh.items.iter().map(key).collect();
        saved
            .items
            .into_iter()
            .filter(|item| !listed.contains(&key(item)))
            .collect()
    };
    fresh.items.extend(older);
    if fresh.kind == ListingKind::Account && !super::preserves_collection_order(&fresh.url) {
        super::sort_newest_first(&mut fresh.items);
    }
    if fresh_more.is_none() {
        fresh.more = None;
        fresh.total = fresh_total.or_else(|| Some(super::count_of(fresh.items.len())));
    } else if overlap {
        fresh.more = saved.more;
        fresh.total = fresh_total.or(saved.total);
    } else {
        fresh.more = fresh_more;
        fresh.total = fresh_total.or(saved.total);
    }
    fresh
}

fn forget(connection: &Connection, link: &str) -> Result<(), HistoryError> {
    connection.execute("DELETE FROM saved_listings WHERE link = ?1", [link])?;
    Ok(())
}

/// Keeps the items a listing doesn't have yet, after those it has.
fn add_items(
    connection: &Connection,
    link: &str,
    items: &[ListedItem],
) -> Result<(), HistoryError> {
    let mut insert = connection.prepare(
        "INSERT OR IGNORE INTO saved_listing_items (link, site, video_id, item) VALUES (?1, ?2, ?3, ?4)",
    )?;
    for item in items {
        let saved = SavedItem {
            video: item.video.clone(),
            approximate_date: item.approximate_date.clone(),
        };
        insert.execute(params![
            link,
            item.video.site,
            item.video.video_id,
            json(&saved)?
        ])?;
    }
    Ok(())
}

fn json(value: &impl Serialize) -> Result<String, HistoryError> {
    serde_json::to_string(value).map_err(|error| HistoryError::Database {
        detail: error.to_string(),
    })
}

/// An item's site and ID, which tell a listing's items apart.
fn key(item: &ListedItem) -> (&str, &str) {
    (item.video.site.as_str(), item.video.video_id.as_str())
}

/// Whether what a listing's picker loaded before (`saved`) still goes with the listing just read (`fresh`, its newest
/// items). It doesn't when `fresh` is whole, so `saved` adds nothing, or when none of its items is among those kept:
/// more came since than the first read lists, so there'd be a gap between the two. What was kept is then forgotten.
pub fn meets(fresh: &Listing, saved: &Listing) -> bool {
    let listed: HashSet<_> = fresh.items.iter().map(key).collect();
    fresh.more.is_some() && saved.items.iter().any(|item| listed.contains(&key(item)))
}

/// A listing just read (`fresh`) with what its picker loaded before (`saved`, which `meets` it): the items `fresh`
/// doesn't have after its own, an account's by date, and the next ones starting where `saved` stopped.
pub fn with_saved(mut fresh: Listing, saved: Listing) -> Listing {
    let older: Vec<ListedItem> = {
        let listed: HashSet<_> = fresh.items.iter().map(key).collect();
        saved
            .items
            .into_iter()
            .filter(|item| !listed.contains(&key(item)))
            .collect()
    };
    fresh.items.extend(older);
    if fresh.kind == ListingKind::Account && !super::preserves_collection_order(&fresh.url) {
        super::sort_newest_first(&mut fresh.items);
    }
    fresh.more = saved.more;
    fresh.total = fresh.total.or(saved.total);
    fresh
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: &str = "https://x.com/someone/media";
    const NOW: i64 = 1_800_000_000;

    fn item(id: &str, date: &str) -> ListedItem {
        ListedItem {
            video: VideoInfo {
                site: "twitter".to_owned(),
                site_name: "x.com".to_owned(),
                video_id: id.to_owned(),
                url: format!("https://x.com/someone/status/{id}"),
                title: format!("Post {id}"),
                uploader: None,
                account: None,
                duration_seconds: None,
                upload_date: Some(date.to_owned()),
                thumbnail_url: None,
                best_height: None,
                post: None,
                files: None,
                post_files: Vec::new(),
                shared_files: Vec::new(),
                playlist: Some("someone".to_owned()),
                tags: Vec::new(),
                pixiv: None,
                fanbox: None,
                links: Vec::new(),
                trackers: Vec::new(),
                direct: None,
                checksum: None,
            },
            approximate_date: None,
            last_download: None,
            in_queue: false,
        }
    }

    fn more(read: u32) -> ListingMore {
        ListingMore {
            link: LINK.to_owned(),
            title: "someone".to_owned(),
            read,
            cursor: Some(format!("page-after-{read}")),
            channel_id: None,
            media: None,
            cookie_source: None,
            cookie_container: None,
        }
    }

    fn listing(items: Vec<ListedItem>, more: Option<ListingMore>) -> Listing {
        Listing {
            kind: ListingKind::Account,
            title: "someone".to_owned(),
            uploader: None,
            site_name: "x.com".to_owned(),
            url: "https://x.com/someone".to_owned(),
            thumbnail_url: Some("https://pbs.twimg.com/picture.jpg".to_owned()),
            total: None,
            media_total: Some(372),
            pace: Some(ListingPace {
                items: 1_000,
                pause_seconds: 900,
            }),
            newest_only: true,
            items,
            more,
            also_read: Vec::new(),
            resolved_cookies: None,
        }
    }

    fn listings() -> SavedListings {
        SavedListings::new(Arc::new(Database::open_in_memory().unwrap()), NOW)
    }

    fn ids(listing: &Listing) -> Vec<&str> {
        listing
            .items
            .iter()
            .map(|item| item.video.video_id.as_str())
            .collect()
    }

    #[test]
    fn keeps_a_listing_and_what_its_picker_loads() {
        let saved = listings();
        assert_eq!(saved.load(LINK, NOW).unwrap(), None);

        let shown = listing(
            vec![item("9", "2026-11-09"), item("8", "2026-11-08")],
            Some(more(2)),
        );
        saved.start(LINK, &shown, NOW).unwrap();
        assert_eq!(saved.load(LINK, NOW).unwrap(), Some(shown.clone()));

        // A batch that starts with an item listed before, which is kept once.
        let batch = MoreItems {
            items: vec![item("8", "2026-11-08"), item("7", "2026-11-07")],
            more: Some(more(3)),
            total: None,
        };
        saved.add(LINK, &batch, NOW + 60).unwrap();
        let kept = saved.load(LINK, NOW + 60).unwrap().unwrap();
        assert_eq!(ids(&kept), ["9", "8", "7"]);
        assert_eq!(kept.more, Some(more(3)));
        assert_eq!(kept.media_total, Some(372));

        // The last batch: nothing more, and how many there are.
        let last = MoreItems {
            items: vec![item("6", "2026-11-06")],
            more: None,
            total: Some(4),
        };
        saved.add(LINK, &last, NOW + 120).unwrap();
        let kept = saved.load(LINK, NOW + 120).unwrap().unwrap();
        assert_eq!(
            (ids(&kept).len(), &kept.more, kept.total),
            (4, &None, Some(4))
        );
    }

    #[test]
    fn keeps_nothing_for_a_listing_never_started() {
        let saved = listings();
        let batch = MoreItems {
            items: vec![item("7", "2026-11-07")],
            more: Some(more(3)),
            total: None,
        };
        saved.add(LINK, &batch, NOW).unwrap();
        assert_eq!(saved.load(LINK, NOW).unwrap(), None);
    }

    #[test]
    fn forgets_what_was_kept_too_long_ago() {
        let database = Arc::new(Database::open_in_memory().unwrap());
        let saved = SavedListings::new(Arc::clone(&database), NOW);
        let shown = listing(vec![item("9", "2026-11-09")], Some(more(1)));
        saved.start(LINK, &shown, NOW).unwrap();
        assert!(saved.load(LINK, NOW + KEEP_FOR).unwrap().is_some());
        assert_eq!(saved.load(LINK, NOW + KEEP_FOR + 1).unwrap(), None);

        saved.start(LINK, &shown, NOW).unwrap();
        let count = |table: &str| {
            database
                .lock()
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                    row.get::<_, i64>(0)
                })
                .unwrap()
        };
        assert_eq!(
            (count("saved_listings"), count("saved_listing_items")),
            (1, 1)
        );
        // The next start forgets it, with its items.
        SavedListings::new(Arc::clone(&database), NOW + KEEP_FOR + 1);
        assert_eq!(
            (count("saved_listings"), count("saved_listing_items")),
            (0, 0)
        );
    }

    #[test]
    fn forgets_a_listing_when_told() {
        let saved = listings();
        saved
            .start(
                LINK,
                &listing(vec![item("9", "2026-11-09")], Some(more(1))),
                NOW,
            )
            .unwrap();
        saved.forget(LINK).unwrap();
        assert_eq!(saved.load(LINK, NOW).unwrap(), None);
    }

    #[test]
    fn adds_what_was_kept_to_the_listing_just_read() {
        // A new post came since: it leads, and the older ones kept follow by date.
        let fresh = listing(
            vec![
                item("10", "2026-11-10"),
                item("9", "2026-11-09"),
                item("8", "2026-11-08"),
            ],
            Some(more(3)),
        );
        let kept = listing(
            vec![
                item("9", "2026-11-09"),
                item("8", "2026-11-08"),
                item("7", "2026-11-07"),
                item("6", "2026-11-06"),
            ],
            Some(more(4)),
        );
        assert!(meets(&fresh, &kept));
        let merged = with_saved(fresh, kept);
        assert_eq!(ids(&merged), ["10", "9", "8", "7", "6"]);
        assert_eq!(
            merged.more,
            Some(more(4)),
            "the next ones start where the picker stopped"
        );

        // Kept whole: nothing more to load.
        let fresh = listing(vec![item("9", "2026-11-09")], Some(more(1)));
        let mut kept = listing(vec![item("9", "2026-11-09"), item("8", "2026-11-08")], None);
        kept.total = Some(2);
        assert!(meets(&fresh, &kept));
        let merged = with_saved(fresh, kept);
        assert_eq!(
            (ids(&merged), &merged.more, merged.total),
            (vec!["9", "8"], &None, Some(2))
        );
    }

    #[test]
    fn leaves_out_what_was_kept_when_it_no_longer_meets_the_listing() {
        // Everything listed is newer than what was kept: posts between the two may be missing.
        let fresh = listing(vec![item("20", "2026-11-20")], Some(more(1)));
        let kept = listing(vec![item("9", "2026-11-09")], Some(more(4)));
        assert!(!meets(&fresh, &kept));

        // The listing is whole as read.
        let whole = listing(vec![item("9", "2026-11-09")], None);
        assert!(!meets(&whole, &kept));
    }

    #[test]
    fn a_channels_items_keep_their_order() {
        let mut fresh = listing(
            vec![item("b", "2026-11-01"), item("a", "2026-11-05")],
            Some(more(2)),
        );
        fresh.kind = ListingKind::Channel;
        let mut kept = listing(
            vec![item("a", "2026-11-05"), item("c", "2026-11-09")],
            Some(more(3)),
        );
        kept.kind = ListingKind::Channel;
        let merged = with_saved(fresh, kept);
        assert_eq!(
            ids(&merged),
            ["b", "a", "c"],
            "as listed, whatever their dates"
        );
    }

    fn pending_store() -> (Arc<Database>, PendingListings) {
        let database = Arc::new(Database::open_in_memory().unwrap());
        let store = PendingListings::new(Arc::clone(&database));
        (database, store)
    }

    fn item_key(id: &str) -> ItemKey {
        ItemKey {
            site: "twitter".to_owned(),
            video_id: id.to_owned(),
        }
    }

    #[test]
    fn pending_listings_save_page_one_and_whole_listings_and_never_auto_prune() {
        let (database, store) = pending_store();
        let partial = listing(
            vec![item("9", "2026-11-09"), item("8", "2026-11-08")],
            Some(more(2)),
        );
        store.save(1, &partial, NOW).unwrap();

        let mut whole = listing(vec![item("1", "2026-11-01")], None);
        whole.kind = ListingKind::Playlist;
        whole.newest_only = false;
        whole.total = Some(1);
        store.save(2, &whole, NOW - 100 * 24 * 60 * 60).unwrap();

        // Reopening a fresh PendingListings handle 100+ days later keeps everything.
        let reopened = PendingListings::new(Arc::clone(&database));
        let (loaded_partial, ticks) = reopened.load(1).unwrap().unwrap();
        assert_eq!(loaded_partial, partial);
        assert_eq!(ticks, None);
        let (loaded_whole, _) = reopened.load(2).unwrap().unwrap();
        assert_eq!(loaded_whole, whole);
    }

    #[test]
    fn pending_listings_add_batches_set_total_and_persist_ticks() {
        let (_database, store) = pending_store();
        let mut shown = listing(
            vec![item("9", "2026-11-09"), item("8", "2026-11-08")],
            Some(more(2)),
        );
        shown.kind = ListingKind::Channel;
        shown.total = None;
        store.save(5, &shown, NOW).unwrap();
        store.set_total(5, 42).unwrap();

        let batch = MoreItems {
            items: vec![item("8", "2026-11-08"), item("7", "2026-11-07")],
            more: Some(more(3)),
            total: None,
        };
        store.add_batch(5, &batch, NOW + 30).unwrap();

        let ticks = SavedTicks {
            listed: vec![item_key("9"), item_key("8"), item_key("7")],
            selected: vec![item_key("9"), item_key("7")],
        };
        store.save_ticks(5, &ticks).unwrap();

        let (loaded, loaded_ticks) = store.load(5).unwrap().unwrap();
        assert_eq!(ids(&loaded), ["9", "8", "7"]);
        assert_eq!(loaded.total, Some(42));
        assert_eq!(loaded.more, Some(more(3)));
        assert_eq!(loaded_ticks, Some(ticks));

        let summaries = store.summaries().unwrap();
        let summary = summaries.get(&5).unwrap();
        assert_eq!(summary.item_count, 3);
        assert_eq!(summary.picked_count, Some(2));
        assert_eq!(summary.total, Some(42));
        assert!(summary.has_more);
    }

    #[test]
    fn merge_refresh_keeps_older_items_and_updates_metadata() {
        let mut updated = item("9", "2026-11-09");
        updated.video.title = "Updated Title 9".to_owned();
        let fresh = listing(vec![item("10", "2026-11-10"), updated], Some(more(2)));
        let saved = listing(
            vec![
                item("9", "2026-11-09"),
                item("8", "2026-11-08"),
                item("7", "2026-11-07"),
            ],
            Some(more(3)),
        );
        let merged = merge_refresh(fresh, saved);
        assert_eq!(ids(&merged), ["10", "9", "8", "7"]);
        assert_eq!(merged.items[1].video.title, "Updated Title 9");
        assert_eq!(merged.more, Some(more(3)), "no gap keeps saved cursor");

        // Gap (>50 new posts): keep older saved items AND move cursor to fresh.more to bridge the gap.
        let fresh_gap = listing(vec![item("20", "2026-11-20")], Some(more(1)));
        let saved_old = listing(vec![item("9", "2026-11-09")], Some(more(4)));
        let bridged = merge_refresh(fresh_gap, saved_old);
        assert_eq!(ids(&bridged), ["20", "9"]);
        assert_eq!(bridged.more, Some(more(1)));

        // Channel refresh keeps fresh order before older saved items.
        let mut ch_fresh = listing(
            vec![item("new", "2026-11-10"), item("a", "2026-11-01")],
            Some(more(2)),
        );
        ch_fresh.kind = ListingKind::Channel;
        let mut ch_saved = listing(
            vec![item("a", "2026-11-01"), item("old", "2026-11-05")],
            Some(more(3)),
        );
        ch_saved.kind = ListingKind::Channel;
        let ch_merged = merge_refresh(ch_fresh, ch_saved);
        assert_eq!(ids(&ch_merged), ["new", "a", "old"]);
    }

    #[test]
    fn pending_listings_save_preserves_ticks_across_refresh() {
        let (_database, store) = pending_store();
        let initial = listing(vec![item("9", "2026-11-09")], Some(more(1)));
        store.save(1, &initial, NOW).unwrap();
        let ticks = SavedTicks {
            listed: vec![item_key("9")],
            selected: vec![item_key("9")],
        };
        store.save_ticks(1, &ticks).unwrap();

        let refreshed = listing(
            vec![item("10", "2026-11-10"), item("9", "2026-11-09")],
            Some(more(2)),
        );
        store.save(1, &refreshed, NOW + 60).unwrap();

        let (loaded, loaded_ticks) = store.load(1).unwrap().unwrap();
        assert_eq!(ids(&loaded), ["10", "9"]);
        assert_eq!(loaded_ticks, Some(ticks));
        assert_eq!(
            store.summaries().unwrap().get(&1).unwrap().picked_count,
            Some(1)
        );
    }

    #[test]
    fn pending_listings_prune_orphans_and_adopt_legacy() {
        let database = Arc::new(Database::open_in_memory().unwrap());
        {
            let connection = database.lock();
            connection
                .execute(
                    "INSERT INTO pending_links (id, link, state, start_when_read, added_at, caught)
                     VALUES (10, 'https://x.com/someone', 'pick', 0, 100, 0)",
                    [],
                )
                .unwrap();
        }
        let legacy = SavedListings::new(Arc::clone(&database), NOW);
        let shown = listing(
            vec![item("9", "2026-11-09"), item("8", "2026-11-08")],
            Some(more(2)),
        );
        legacy.start(LINK, &shown, NOW - 90 * 24 * 60 * 60).unwrap();
        legacy
            .start("https://x.com/other/media", &shown, NOW)
            .unwrap();

        let store = PendingListings::new(Arc::clone(&database));
        store
            .adopt_legacy(&[(10, "https://x.com/someone")], NOW)
            .unwrap();
        // Save an orphan row (pending_id 99 not in pending_links) and verify prune_orphans drops only 99.
        store.save(99, &shown, NOW).unwrap();
        store.prune_orphans().unwrap();

        assert!(store.load(10).unwrap().is_some());
        assert_eq!(ids(&store.load(10).unwrap().unwrap().0), ["9", "8"]);
        assert_eq!(store.load(99).unwrap(), None);

        let legacy_left: i64 = database
            .lock()
            .query_row("SELECT count(*) FROM saved_listings", [], |row| row.get(0))
            .unwrap();
        assert_eq!(legacy_left, 0);
    }

    #[test]
    fn collection_listings_preserve_native_order_across_save_and_refresh() {
        let (_database, store) = pending_store();
        let mut bookmarks = listing(
            vec![item("old", "2020-01-01"), item("mid", "2026-10-01")],
            Some(more(2)),
        );
        bookmarks.url = "https://x.com/i/bookmarks".to_owned();
        if let Some(m) = bookmarks.more.as_mut() {
            m.link = bookmarks.url.clone();
        }
        store.save(1, &bookmarks, NOW).unwrap();

        let (loaded, _) = store.load(1).unwrap().unwrap();
        assert_eq!(ids(&loaded), ["old", "mid"]);

        let mut fresh = listing(
            vec![
                item("older-saved-today", "2019-05-05"),
                item("old", "2020-01-01"),
            ],
            Some(more(2)),
        );
        fresh.url = "https://x.com/i/bookmarks".to_owned();
        if let Some(m) = fresh.more.as_mut() {
            m.link = fresh.url.clone();
        }
        let refreshed = merge_refresh(fresh, loaded);
        assert_eq!(ids(&refreshed), ["older-saved-today", "old", "mid"]);

        let mut saved_next = listing(vec![item("oldest", "2018-01-01")], Some(more(5)));
        saved_next.url = "https://x.com/i/bookmarks".to_owned();
        let combined = with_saved(refreshed, saved_next);
        assert_eq!(
            ids(&combined),
            ["older-saved-today", "old", "mid", "oldest"]
        );
    }

    #[test]
    fn incremental_add_batch_deduplicates_and_keeps_latest_cursor() {
        let (_database, store) = pending_store();
        let initial = listing(vec![item("1", "2026-11-10")], Some(more(1)));
        store.save(1, &initial, NOW).unwrap();

        let batch1 = MoreItems {
            items: vec![item("1", "2026-11-10"), item("2", "2026-11-09")],
            more: Some(ListingMore {
                cursor: Some("cursor-after-batch1".to_owned()),
                ..more(2)
            }),
            total: None,
        };
        store.add_batch(1, &batch1, NOW + 1).unwrap();

        let batch2 = MoreItems {
            items: vec![item("2", "2026-11-09"), item("3", "2026-11-08")],
            more: Some(ListingMore {
                cursor: Some("cursor-after-batch2".to_owned()),
                ..more(3)
            }),
            total: Some(3),
        };
        store.add_batch(1, &batch2, NOW + 2).unwrap();

        let (loaded, _) = store.load(1).unwrap().unwrap();
        assert_eq!(ids(&loaded), ["1", "2", "3"]);
        assert_eq!(loaded.total, Some(3));
        assert_eq!(
            loaded.more.as_ref().and_then(|m| m.cursor.as_deref()),
            Some("cursor-after-batch2")
        );
    }
}
