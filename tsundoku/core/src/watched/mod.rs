//! Watched sources: channels, playlists and accounts pinned to check for what's new (the Watched view). Each keeps
//! every item a check or its adding has met (`watched_items`), so what was skipped or downloaded never comes back as
//! new. A check reads the source's listing (`ListingReader`), newest first for a channel or an account, and stops past
//! what it knows (`listing::before_known_ground`), which the reader is told so it can stop reading there too (an
//! account, read its site's first answer first: `listing::read_for_check`); a playlist is compared
//! whole. New items wait on the source's card
//! until they're downloaded, with the source's own folder and preset, or skipped.
//!
//! Checks run by hand for now (Check Now, Check All), on a thread per site (`sites::site_of`, the key the queue's
//! waits use): one at a time on each site, in the order asked, and side by side across sites, so an X account doesn't
//! wait for the Instagram accounts asked before it. They keep to a site's "too many requests" wait as previews do.
//!
//! A source shows its listing's picture, which each check keeps current, unless one of its own pictures was picked for
//! it by hand, with the area of it to show (`picture`).
//!
//! What a check finds starts ticked or unticked on the source's card (`NewItemsStart`): the source's own choice, else
//! Settings → Watched's (`WatchedSettings`). Only the UI reads it: the core never downloads an item nobody picked.
//!
//! A source can say whether the archives its downloads bring are unpacked, and where (`WatchedSource::unpack`), over
//! every rule and Settings → Archives. The queue asks when a download runs (`WatchedChoices`), by the page it was picked
//! from, so a change reaches the downloads already waiting, and a pick from the source's own list in the preview card
//! follows it too.

pub mod picture;
pub mod schedule;
pub use schedule::{EffectiveScheduleMode, WatchedSourceScheduleInfo};
mod store;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::browsers::{CookieAttribution, CookieSource};
use crate::cancel::CancelToken;
use crate::database::Database;
use crate::debug_log::{self, Area};
use crate::downloads::{
    DownloadError, DownloadQueue, QueuePick, QueueSource, SourceChoices, same_browser,
};
use crate::formats::{ItemQuality, QualitySelection};
use crate::history::{History, PastDownload};
use crate::listing::{self, Listing, ListingKind, ListingProgress};
use crate::local_time;
use crate::metadata::{PreviewError, VideoInfo};
use crate::presets::PresetManager;
use crate::rules::{self, Destination, DestinationSource, RuleSubject, RuleUnpacking};
use crate::settings::{
    CookiesBrowser, SettingsStore, SourceScheduleOverride, WatchedSchedule, WatchedSettings,
};
use crate::sites;
use crate::sync::lock;
use picture::{PictureCrop, SourcePicture};
use store::{ItemState, StoredItem, StoredSource, WatchedStore};

/// The most pictures offered to pick from: the listing's, then the newest items'.
const PICTURE_CHOICES_AT_MOST: usize = 500;

/// Reads a watched source's listing, as the preview card reads a channel, playlist or account.
pub trait ListingReader: Send + Sync {
    /// `reached` says whether the items read so far reach what the source saw before (`listing::before_known_ground`),
    /// so a reader that pays for each page, such as Instagram's, can stop there.
    fn read(
        &self,
        url: &str,
        cookie_source: Option<&CookieSource>,
        cancel: &CancelToken,
        reached: &dyn Fn(&Listing) -> bool,
    ) -> Result<Listing, PreviewError>;

    /// Like `read`, streaming `ListingProgress` updates while reading.
    fn read_with_progress(
        &self,
        url: &str,
        cookie_source: Option<&CookieSource>,
        cancel: &CancelToken,
        reached: &dyn Fn(&Listing) -> bool,
        _on_progress: &(dyn Fn(ListingProgress) + Sync),
    ) -> Result<Listing, PreviewError> {
        self.read(url, cookie_source, cancel, reached)
    }
}

/// Live progress update for a watched source check (`progress: None` clears it once done).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchedProgressEvent {
    #[ts(type = "number")]
    pub id: i64,
    pub progress: Option<ListingProgress>,
}

/// Totals for one completed batch of scheduled Watched checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScheduledCheckSummary {
    pub new_items: usize,
    pub sources: usize,
}

/// Told when the watched sources change, to pass them on to the UI.
pub trait WatchedListener: Send + Sync {
    fn changed(&self, sources: &[WatchedSource]);

    /// Told when sources change as part of a scheduled background run (so the UI can avoid yanking from Sources to
    /// All New Items). Defaults to `changed`.
    /// A creator was followed or unfollowed (`WatchedSources::followed_creators`).
    fn followed_changed(&self) {}
    fn changed_scheduled(&self, sources: &[WatchedSource]) {
        self.changed(sources);
    }

    fn progress(&self, _event: &WatchedProgressEvent) {}

    /// Told once when a scheduled batch finishes and found at least one new item.
    fn scheduled_found(&self, _summary: ScheduledCheckSummary) {}
}

/// What the watched sources use.
pub struct WatchedServices {
    pub database: Arc<Database>,
    pub history: Arc<History>,
    pub queue: Arc<DownloadQueue>,
    pub presets: Arc<PresetManager>,
    pub settings: Arc<SettingsStore>,
    pub reader: Arc<dyn ListingReader>,
    pub listener: Arc<dyn WatchedListener>,
    /// Where the pictures picked by hand are kept: the data folder's `pictures\`.
    pub pictures_folder: PathBuf,
}

/// Why an action on the watched sources failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum WatchedError {
    /// The source was removed meanwhile.
    #[error("this source isn't watched anymore")]
    NotFound,
    /// The same listing is watched already.
    #[error("this source is watched already")]
    AlreadyWatched,
    /// Queueing its items failed.
    #[error("{error}")]
    Queue { error: DownloadError },
    /// The database couldn't be read or written.
    #[error("couldn't save the watched sources: {detail}")]
    Storage { detail: String },
    /// A picture picked for the source couldn't be read from its site, or isn't a picture.
    #[error("couldn't get the picture: {detail}")]
    PictureUnavailable { detail: String },
    /// The picture isn't one of the source's, or there's no picture picked to crop.
    #[error("this picture isn't one of the source's")]
    UnknownPicture,
}

/// Whether what a check finds starts ticked on the source's card, to untick what isn't wanted (as before 0.2.22), or
/// unticked, to tick what is. An item downloaded before starts unticked either way.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum NewItemsStart {
    #[default]
    Unticked,
    Ticked,
}

impl NewItemsStart {
    /// As `watched_sources.new_items_start` holds it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Unticked => "unticked",
            Self::Ticked => "ticked",
        }
    }

    /// `None` for a name this version doesn't know (from a newer one): Settings' choice applies.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        match name {
            "unticked" => Some(Self::Unticked),
            "ticked" => Some(Self::Ticked),
            _ => None,
        }
    }
}

/// A pinned channel, playlist or account, as the Watched view shows it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchedSource {
    #[ts(type = "number")]
    pub id: i64,
    /// The listing's own page, which each check reads.
    pub url: String,
    pub kind: ListingKind,
    pub name: String,
    /// A custom name chosen by the user, shown instead of `name` and kept across checks.
    pub custom_name: Option<String>,
    /// The site as people know it ("youtube.com").
    pub site_name: String,
    pub thumbnail_url: Option<String>,
    /// The picture picked for it by hand (Edit → Picture), shown instead of `thumbnail_url`.
    pub picture: Option<SourcePicture>,
    /// Save In: where its downloads go, beating every rule, with the rules' placeholders. `None` lets the rules decide.
    pub folder: Option<String>,
    /// Videos Start As. `None` for the preset a rule picks, else the default.
    pub preset_id: Option<String>,
    /// New Items Start: whether what a check finds starts ticked. `None` for Settings → Watched's choice.
    pub new_items_start: Option<NewItemsStart>,
    /// Unpack Archives: whether the archives its downloads bring are unpacked, and where, over every rule and Settings
    /// → Archives. `None` leaves it to them.
    pub unpack: Option<RuleUnpacking>,
    /// Seconds since 1970.
    #[ts(type = "number")]
    pub added_at: i64,
    #[ts(type = "number | null")]
    pub last_checked_at: Option<i64>,
    /// Why the last check failed, until one works.
    pub last_error: Option<PreviewError>,
    /// A check of it is running or waiting to.
    pub checking: bool,
    /// How many of its items the history has: what the history lists for it (`HistoryQuery::watched_source`).
    pub downloaded_count: u32,
    /// The day its newest item was posted (YYYY-MM-DD, roughly for YouTube), when any of them says.
    pub latest_post: Option<String>,
    /// What checks found that's neither downloaded nor skipped, newest first.
    pub new_items: Vec<WatchedItem>,
    /// Locked posts behind a plan the account doesn't support, newest first: selectable anytime and unlocked on a
    /// future check once accessible.
    pub locked_items: Vec<WatchedItem>,
    /// What was left out of a download, newest first: never new again, and still downloadable.
    pub skipped_items: Vec<WatchedItem>,
    /// Disabled by the user: skipped by Check All, site bulk checks, scheduled checks, All New Items, and the tab badge.
    pub disabled: bool,
    /// Pinned by the user into the top Pinned section in Feeds (preserving pinned state across disable/enable).
    #[serde(default)]
    pub pinned: bool,
    /// Checks found nothing for `WatchedSettings::dormant_after_days`: left out of Check All and scheduled checks until
    /// one finds something or it's woken up.
    pub dormant: bool,
    /// Since when it has found nothing, in seconds since 1970.
    #[ts(type = "number")]
    pub quiet_since: i64,
    /// Explicit `Browser · Profile · Container` cookie source configured for this Feed (`None` = Rules / Automatic).
    #[serde(default)]
    pub cookie_source: Option<CookieSource>,
    /// Last concrete `Browser · Profile · Container` identity resolved when checking or following this Feed.
    #[serde(default)]
    pub resolved_cookies: Option<CookieAttribution>,
    /// Per-source check schedule override (`None` = Follow Global).
    #[serde(default)]
    pub schedule_override: Option<SourceScheduleOverride>,
    /// Core-computed effective schedule summary, cadence metadata, and next due timestamp.
    pub schedule_info: WatchedSourceScheduleInfo,
}

/// An item of a watched source, with what the history and the queue say about it now.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchedItem {
    pub video: VideoInfo,
    /// The day it was posted, when the site only says roughly (YouTube).
    pub approximate_date: Option<String>,
    /// When a check or the adding first met it, in seconds since 1970.
    #[ts(type = "number")]
    pub first_seen_at: i64,
    /// Its latest download, when the history has it.
    pub last_download: Option<PastDownload>,
    /// It's in the download queue and not done yet.
    pub in_queue: bool,
    /// Manual picker tick override persisted in SQLite (`None` = follow default, `Some(true)` = Selected, `Some(false)` = Discarded).
    pub picked: Option<bool>,
}

/// Which state bucket of Watched items manual picker ticks apply to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum WatchedPickerBucket {
    New,
    Locked,
    Skipped,
}

impl WatchedPickerBucket {
    fn item_state(self) -> ItemState {
        match self {
            Self::New => ItemState::New,
            Self::Locked => ItemState::Locked,
            Self::Skipped => ItemState::Skipped,
        }
    }
}

/// One item's persisted tick update (`None` clears the manual override back to its default).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchedTickChange {
    pub key: ItemKey,
    pub picked: Option<bool>,
}

/// An item, by its site and ID as the history keys it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ItemKey {
    pub site: String,
    pub video_id: String,
}

impl ItemKey {
    fn of(video: &VideoInfo) -> Self {
        Self {
            site: video.site.clone(),
            video_id: video.video_id.clone(),
        }
    }
}

/// What's downloaded of the listing when a source is added: asked each time. Every item listed is known from then on,
/// so a check lists only what comes after.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum FirstItems {
    /// Nothing: only what's posted after it's added, which a check lists as new.
    FromNow,
    /// Its first `count` items as listed (the newest, for a channel or an account), but those the history or the
    /// queue has.
    Latest { count: u32 },
    /// The items ticked in the picker, but those the queue has. One the history has is downloaded again, replacing its
    /// file when the preset it starts with is the one it was downloaded with, as the picker's Download Selected does.
    Picked { items: Vec<ItemKey> },
    /// Everything listed, but what the history or the queue has.
    All,
}

/// One item of the listing a source is added from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ListedVideo {
    pub video: VideoInfo,
    pub approximate_date: Option<String>,
}

/// Watch, from the preview card's picker: the listing as it was read, and what to do with it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NewWatchedSource {
    pub url: String,
    pub kind: ListingKind,
    pub name: String,
    #[serde(default)]
    pub custom_name: Option<String>,
    pub site_name: String,
    pub thumbnail_url: Option<String>,
    pub items: Vec<ListedVideo>,
    pub first: FirstItems,
    pub folder: Option<String>,
    pub preset_id: Option<String>,
    #[serde(default)]
    pub cookie_source: Option<CookieSource>,
    #[serde(default)]
    pub resolved_cookies: Option<CookieAttribution>,
}

/// Result of watching a listing from the picker (`add_watched_source`): the new source's ID and every item queued now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AddedWatchedSource {
    #[ts(type = "number")]
    pub id: i64,
    pub queued: Vec<ItemKey>,
}

/// Editable fields for an existing watched source (`edit_watched_source`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchedEditParams {
    pub custom_name: Option<String>,
    pub folder: Option<String>,
    pub preset_id: Option<String>,
    pub new_items_start: Option<NewItemsStart>,
    pub unpack: Option<RuleUnpacking>,
    pub cookie_source: Option<CookieSource>,
    #[serde(default)]
    pub schedule_override: Option<SourceScheduleOverride>,
}

/// Request to resolve a live Save In folder preview for a watched source or a listing being watched.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchedFolderPreviewRequest {
    #[serde(default)]
    #[ts(type = "number | null")]
    pub source_id: Option<i64>,
    #[serde(default)]
    pub sample_video: Option<VideoInfo>,
    #[serde(default)]
    pub sample_index: u32,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub preset_id: Option<String>,
}

/// Resolved Save In folder preview using a real item from the watched source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchedFolderPreview {
    pub destination: Destination,
    pub sample_title: String,
    pub sample_uploader: Option<String>,
    pub sample_account: Option<String>,
    pub sample_count: u32,
    pub sample_index: u32,
}

#[derive(Default)]
struct ScheduledBatch {
    pending: HashSet<i64>,
    new_items: usize,
    sources_with_new: usize,
}

#[derive(Default)]
struct CheckWaveStats {
    started_at: Option<Instant>,
    sources: usize,
    new_items: usize,
    failed: usize,
}

pub struct WatchedSources {
    store: WatchedStore,
    history: Arc<History>,
    queue: Arc<DownloadQueue>,
    presets: Arc<PresetManager>,
    settings: Arc<SettingsStore>,
    reader: Arc<dyn ListingReader>,
    listener: Arc<dyn WatchedListener>,
    pictures_folder: PathBuf,
    /// The creators followed, as `followed_creators` gives them.
    followed: Mutex<HashSet<String>>,
    /// Sources whose check is running or waiting.
    checking: Mutex<HashSet<i64>>,
    /// Elapsed stats across an active check wave, summarized once `checking` empties.
    check_wave: Mutex<CheckWaveStats>,
    /// Active scheduled check batch, summarized into one notification when `pending` empties.
    scheduled_batch: Mutex<ScheduledBatch>,
    /// Each site's checks' thread, by the site's key (`check_site`), started with its first check.
    to_check: Mutex<HashMap<String, Sender<i64>>>,
    /// Wakes the background scheduler thread on settings changes, resume, or drop (`true` = stopped).
    scheduler_wake: Arc<(Mutex<bool>, Condvar)>,
    scheduler_started: AtomicBool,
    /// Itself, for the checks' threads, which end once it's gone.
    this: Weak<WatchedSources>,
}

impl Drop for WatchedSources {
    fn drop(&mut self) {
        let (stopped, wake) = &*self.scheduler_wake;
        *lock(stopped) = true;
        wake.notify_all();
    }
}

impl WatchedSources {
    pub fn open(services: WatchedServices) -> Arc<Self> {
        let sources = Arc::new_cyclic(|this| Self {
            store: WatchedStore::new(services.database),
            history: services.history,
            queue: services.queue,
            presets: services.presets,
            settings: services.settings,
            reader: services.reader,
            listener: services.listener,
            pictures_folder: services.pictures_folder,
            followed: Mutex::default(),
            checking: Mutex::default(),
            check_wave: Mutex::default(),
            scheduled_batch: Mutex::default(),
            to_check: Mutex::default(),
            scheduler_wake: Arc::new((Mutex::new(false), Condvar::new())),
            scheduler_started: AtomicBool::new(false),
            this: this.clone(),
        });
        sources.settle_pictures();
        sources.note_followed();
        sources
    }

    /// Every source, in the order added, with its new and skipped items.
    pub fn list(&self) -> Result<Vec<WatchedSource>, WatchedError> {
        let checking = lock(&self.checking).clone();
        let sources = self.store.sources()?;
        let downloaded = self.store.downloaded_counts()?;
        sources
            .into_iter()
            .map(|source| {
                let items = self.store.items(source.id)?;
                let is_checking = checking.contains(&source.id);
                let count = downloaded.get(&source.id).copied().unwrap_or(0);
                Ok(self.present(source, items, is_checking, count))
            })
            .collect()
    }

    /// Pins a listing read by the preview card, and queues what `first` says with the source's choices, as Download
    /// Selected on its card would. Every item listed is known from then on: those queued as queued, the rest as seen.
    /// The items are queued before the source is kept, so one that can't be queued leaves nothing watched.
    pub fn add(&self, new: NewWatchedSource) -> Result<i64, WatchedError> {
        self.add_with_queued(new).map(|added| added.id)
    }

    /// Like `add`, also returning the keys of items queued by `first` so callers (such as Watch & Keep Picking) can
    /// mark them In Downloads immediately.
    pub fn add_with_queued(
        &self,
        new: NewWatchedSource,
    ) -> Result<AddedWatchedSource, WatchedError> {
        let cookie_source = new.cookie_source.and_then(CookieSource::normalized);
        if self
            .store
            .find_by_url_and_source(&new.url, cookie_source.as_ref())?
            .is_some()
        {
            return Err(WatchedError::AlreadyWatched);
        }
        let now = now_seconds();
        let preset_id_trimmed = blank_to_none(new.preset_id);
        let banned_tags = self.settings.get().downloads.pixiv_banned_tags;
        let picked: HashSet<&ItemKey> = match &new.first {
            FirstItems::Picked { items } => items.iter().collect(),
            _ => HashSet::new(),
        };
        let mut seen = HashSet::new();
        let mut items = Vec::new();
        for (position, listed) in new.items.into_iter().enumerate() {
            let key = ItemKey::of(&listed.video);
            if !seen.insert(key.clone()) {
                continue;
            }
            let asks_quality = self.resolves_to_ask(preset_id_trimmed.as_deref(), &listed.video);
            let is_banned = crate::pixiv_tags::is_banned(&listed.video, &banned_tags);
            let state = match &new.first {
                FirstItems::FromNow => ItemState::Seen,
                FirstItems::Latest { count } => {
                    if seen.len() <= *count as usize
                        && !is_banned
                        && !self.downloaded_or_queued(&listed.video)
                    {
                        if listed.video.is_locked() {
                            ItemState::Locked
                        } else if asks_quality {
                            ItemState::New
                        } else {
                            ItemState::Queued
                        }
                    } else {
                        ItemState::Seen
                    }
                }
                FirstItems::Picked { .. } => {
                    if picked.contains(&key)
                        && !self
                            .queue
                            .contains(&listed.video.site, &listed.video.video_id)
                    {
                        ItemState::Queued
                    } else {
                        ItemState::Seen
                    }
                }
                FirstItems::All => {
                    if !is_banned && !self.downloaded_or_queued(&listed.video) {
                        if listed.video.is_locked() {
                            ItemState::Locked
                        } else if asks_quality {
                            ItemState::New
                        } else {
                            ItemState::Queued
                        }
                    } else {
                        ItemState::Seen
                    }
                }
            };
            items.push(StoredItem {
                video: listed.video,
                approximate_date: listed.approximate_date,
                state,
                first_seen_at: now,
                position: i64::try_from(position).unwrap_or(i64::MAX),
                picked: None,
            });
        }
        let source = StoredSource {
            id: 0,
            url: new.url,
            kind: new.kind,
            name: new.name,
            custom_name: blank_to_none(new.custom_name),
            site_name: new.site_name,
            thumbnail_url: new.thumbnail_url,
            picture: None,
            folder: blank_to_none(new.folder),
            preset_id: preset_id_trimmed,
            new_items_start: None,
            unpack: None,
            added_at: now,
            last_checked_at: Some(now),
            last_error: None,
            disabled: false,
            pinned: false,
            cookie_source,
            resolved_cookies: new.resolved_cookies,
            schedule_override: None,
            last_found_at: None,
            last_worked_at: Some(now),
            woken_at: None,
        };
        let queued: Vec<ItemKey> = items
            .iter()
            .filter(|item| item.state == ItemState::Queued)
            .map(|item| ItemKey::of(&item.video))
            .collect();
        let download_folder = self.settings.get().downloads.resolved_folder();
        let picks: Vec<QueuePick> = items
            .iter()
            .filter(|item| item.state == ItemState::Queued)
            .map(|item| {
                let pick = self.pick_for(&source, &item.video, &download_folder, None);
                QueuePick {
                    overwrite: self.replaces_its_download(&pick),
                    ..pick
                }
            })
            .collect();
        if !picks.is_empty() {
            self.queue
                .add_many(picks, Some(queue_source(&source)))
                .map_err(|error| WatchedError::Queue { error })?;
        }
        let id = self.store.insert_source(&source, &items)?;
        self.notify();
        Ok(AddedWatchedSource { id, queued })
    }

    /// Changes a source's Name (`None` for the site's name), Save In, Videos Start As, New Items Start (`None` for
    /// Settings') and Unpack Archives (`None` for the rules', else Settings').
    pub fn edit(
        &self,
        id: i64,
        custom_name: Option<String>,
        folder: Option<String>,
        preset_id: Option<String>,
        new_items_start: Option<NewItemsStart>,
        unpack: Option<RuleUnpacking>,
    ) -> Result<(), WatchedError> {
        self.store.set_choices(
            id,
            store::StoredChoices {
                custom_name: blank_to_none(custom_name),
                folder: blank_to_none(folder),
                preset_id: blank_to_none(preset_id),
                new_items_start,
                unpack,
                cookie_source: None,
                schedule_override: None,
            },
        )?;
        self.notify();
        Ok(())
    }

    /// Updates editable settings of an existing watched source, including its cookie source override.
    pub fn edit_source(&self, id: i64, params: WatchedEditParams) -> Result<(), WatchedError> {
        let current = self.store.source(id)?.ok_or(WatchedError::NotFound)?;
        let cookie_source = params.cookie_source.and_then(CookieSource::normalized);
        if let Some(other) = self
            .store
            .find_by_url_and_source(&current.url, cookie_source.as_ref())?
            && other != id
        {
            return Err(WatchedError::AlreadyWatched);
        }
        let source_changed = current.cookie_source != cookie_source;
        self.store.set_choices(
            id,
            store::StoredChoices {
                custom_name: blank_to_none(params.custom_name),
                folder: blank_to_none(params.folder),
                preset_id: blank_to_none(params.preset_id),
                new_items_start: params.new_items_start,
                unpack: params.unpack,
                cookie_source: Some(cookie_source),
                schedule_override: Some(
                    params
                        .schedule_override
                        .map(SourceScheduleOverride::checked),
                ),
            },
        )?;
        if source_changed {
            self.store.set_resolved_cookies(id, None)?;
        }
        self.scheduler_wake.1.notify_all();
        self.notify();
        Ok(())
    }

    /// Updates only the per-source check schedule override (`None` = Follow Global).
    pub fn set_schedule_override(
        &self,
        id: i64,
        schedule_override: Option<SourceScheduleOverride>,
    ) -> Result<(), WatchedError> {
        let checked = schedule_override.map(SourceScheduleOverride::checked);
        let had_schedule = self.schedule_enabled();
        self.store.set_schedule_override(id, checked)?;
        let has_schedule = self.schedule_enabled();
        if had_schedule != has_schedule {
            let _ = self
                .settings
                .update(|settings| settings.paused.watched = false);
        }
        self.scheduler_wake.1.notify_all();
        self.notify();
        Ok(())
    }

    /// Switches only the `CookieSource` override of an existing watched source in 1 click.
    pub fn set_cookie_source(
        &self,
        id: i64,
        cookie_source: Option<CookieSource>,
    ) -> Result<(), WatchedError> {
        let current = self.store.source(id)?.ok_or(WatchedError::NotFound)?;
        let cookie_source = cookie_source.and_then(CookieSource::normalized);
        if current.cookie_source == cookie_source {
            return Ok(());
        }
        if let Some(other) = self
            .store
            .find_by_url_and_source(&current.url, cookie_source.as_ref())?
            && other != id
        {
            return Err(WatchedError::AlreadyWatched);
        }
        self.store.set_cookie_source(id, cookie_source.as_ref())?;
        self.notify();
        Ok(())
    }

    /// Stops watching a source, forgetting its items and its picture. What was queued from it stays in the queue.
    pub fn remove(&self, id: i64) -> Result<(), WatchedError> {
        let picture = self.store.source(id)?.and_then(|source| source.picture);
        self.store.delete_source(id)?;
        if let Some(picture) = picture {
            picture::delete(&self.pictures_folder, &picture.file);
        }
        self.notify();
        Ok(())
    }

    /// The pictures a source can show instead of its listing's: the listing's own first, then each item's, newest
    /// first, a post's files one by one, each once, `PICTURE_CHOICES_AT_MOST` at most.
    pub fn picture_choices(&self, id: i64) -> Result<Vec<String>, WatchedError> {
        let source = self.store.source(id)?.ok_or(WatchedError::NotFound)?;
        let items = self.store.items(id)?;
        let mut seen = HashSet::new();
        let pictures = source
            .thumbnail_url
            .into_iter()
            .chain(items.into_iter().flat_map(|item| {
                let video = item.video;
                let files: Vec<String> = video
                    .post_files
                    .into_iter()
                    .filter_map(|file| file.thumbnail_url)
                    .collect();
                if files.is_empty() {
                    video.thumbnail_url.into_iter().collect()
                } else {
                    files
                }
            }));
        Ok(pictures
            .filter(|url| seen.insert(url.clone()))
            .take(PICTURE_CHOICES_AT_MOST)
            .collect())
    }

    /// Custom: shows one of the source's pictures (`picture_choices`) instead of its listing's, the `crop` of it. The
    /// picture is read with `read` and kept in the data folder, since sites' links expire; the one it replaces is
    /// deleted.
    pub fn pick_picture(
        &self,
        id: i64,
        url: &str,
        crop: PictureCrop,
        read: &dyn Fn(&str) -> Result<Vec<u8>, WatchedError>,
    ) -> Result<(), WatchedError> {
        if !self.picture_choices(id)?.iter().any(|choice| choice == url) {
            return Err(WatchedError::UnknownPicture);
        }
        let bytes = read(url)?;
        let file = picture::save(&self.pictures_folder, id, &bytes)?;
        let before = self.store.source(id)?.and_then(|source| source.picture);
        let picked = SourcePicture {
            file: file.clone(),
            crop: crop.checked(),
        };
        if let Err(error) = self.store.set_picture(id, Some(&picked)) {
            if before.as_ref().is_none_or(|before| before.file != file) {
                picture::delete(&self.pictures_folder, &file);
            }
            return Err(error);
        }
        if let Some(before) = before.filter(|before| before.file != file) {
            picture::delete(&self.pictures_folder, &before.file);
        }
        self.notify();
        Ok(())
    }

    /// Shows another area of the picture picked for the source.
    pub fn crop_picture(&self, id: i64, crop: PictureCrop) -> Result<(), WatchedError> {
        let source = self.store.source(id)?.ok_or(WatchedError::NotFound)?;
        let picture = source.picture.ok_or(WatchedError::UnknownPicture)?;
        self.store.set_picture(
            id,
            Some(&SourcePicture {
                file: picture.file,
                crop: crop.checked(),
            }),
        )?;
        self.notify();
        Ok(())
    }

    /// Automatic: the source shows its listing's picture again, and the one picked for it is deleted.
    pub fn reset_picture(&self, id: i64) -> Result<(), WatchedError> {
        let source = self.store.source(id)?.ok_or(WatchedError::NotFound)?;
        self.store.set_picture(id, None)?;
        if let Some(picture) = source.picture {
            picture::delete(&self.pictures_folder, &picture.file);
        }
        self.notify();
        Ok(())
    }

    /// Deletes what the pictures folder holds that no source shows: a source's removed while the app closed, a
    /// picture half written as it quit. Best effort: a folder that can't be read is left alone.
    fn settle_pictures(&self) {
        let Ok(shown) = self.store.picture_files() else {
            return;
        };
        let Ok(entries) = fs::read_dir(&self.pictures_folder) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().into_owned();
            let half_written = name
                .strip_suffix(".part")
                .is_some_and(|name| picture::kind_of_file(name).is_some());
            if half_written {
                let _ = fs::remove_file(entry.path());
            } else if !shown.contains(&name) {
                picture::delete(&self.pictures_folder, &name);
            }
        }
    }

    /// Settings → Watched options.
    pub fn options(&self) -> WatchedSettings {
        self.settings.get().watched.checked()
    }

    /// Whether automatic scheduled checks are currently active globally OR via any enabled source's override.
    pub fn schedule_enabled(&self) -> bool {
        let watched = self.options();
        if watched.schedule.is_enabled() {
            return true;
        }
        self.store.sources().is_ok_and(|sources| {
            sources.iter().any(|source| {
                !self.is_effectively_disabled(source, &watched)
                    && source
                        .schedule_override
                        .is_some_and(SourceScheduleOverride::is_enabled)
            })
        })
    }

    /// Saves Settings → Watched. Changing whether automatic checks are active clears Pause Everything's pause of them.
    pub fn set_options(&self, options: WatchedSettings) -> Result<WatchedSettings, DownloadError> {
        let options = options.checked();
        let had_schedule = self.schedule_enabled();
        self.settings
            .update(|settings| {
                settings.watched = options.clone();
            })
            .map_err(|error| DownloadError::Storage {
                detail: error.to_string(),
            })?;
        let has_schedule = self.schedule_enabled();
        if had_schedule != has_schedule {
            let _ = self
                .settings
                .update(|settings| settings.paused.watched = false);
        }
        self.scheduler_wake.1.notify_all();
        self.notify();
        Ok(options)
    }

    /// Enables or disables a single watched source, independently of its site's toggle.
    pub fn set_disabled(&self, id: i64, disabled: bool) -> Result<(), WatchedError> {
        self.store.set_disabled(id, disabled)?;
        self.scheduler_wake.1.notify_all();
        self.notify();
        Ok(())
    }

    /// Wake Up: a dormant source goes back among the others, its silence and its automatic checks starting over.
    pub fn wake_up(&self, id: i64) -> Result<(), WatchedError> {
        self.store.set_woken(id, now_seconds())?;
        self.scheduler_wake.1.notify_all();
        self.notify();
        Ok(())
    }

    /// Pins or unpins a single watched source to the top Pinned section in Feeds.
    pub fn set_pinned(&self, id: i64, pinned: bool) -> Result<(), WatchedError> {
        self.store.set_pinned(id, pinned)?;
        self.notify();
        Ok(())
    }

    /// Enables or disables an entire site (`WatchedSettings::disabled_sites`) independently of per-source toggles.
    pub fn set_site_disabled(
        &self,
        site_name: &str,
        disabled: bool,
    ) -> Result<WatchedSettings, DownloadError> {
        let key = site_name.trim().to_ascii_lowercase();
        if key.is_empty() {
            return Ok(self.options());
        }
        let saved = self
            .settings
            .update(|settings| {
                let mut next = settings.watched.clone();
                if disabled {
                    next.disabled_sites.push(key.clone());
                } else {
                    next.disabled_sites.retain(|each| each != &key);
                }
                settings.watched = next.checked();
                settings.watched.clone()
            })
            .map_err(|error| DownloadError::Storage {
                detail: error.to_string(),
            })?;
        self.scheduler_wake.1.notify_all();
        self.notify();
        Ok(saved)
    }

    fn is_effectively_disabled(&self, source: &StoredSource, watched: &WatchedSettings) -> bool {
        source.disabled || watched.is_site_disabled(&source.site_name)
    }

    /// Pauses or resumes automatic scheduled checks for Pause Everything (`pause`).
    pub fn set_schedule_paused(&self, paused: bool) -> Result<(), DownloadError> {
        if self.settings.get().paused.watched == paused {
            return Ok(());
        }
        self.settings
            .update(|settings| settings.paused.watched = paused)
            .map_err(|error| DownloadError::Storage {
                detail: error.to_string(),
            })?;
        debug_log::write(
            Area::Watched,
            format_args!(
                "scheduled checks {} (Pause Everything)",
                if paused { "paused" } else { "resumed" }
            ),
        );
        if !paused {
            self.scheduler_wake.1.notify_all();
        }
        Ok(())
    }

    /// Whether the last check of `source` waits for a browser that's still closed (`browser_connected`).
    fn waits_for_browser(&self, source: &StoredSource) -> bool {
        matches!(source.last_error, Some(PreviewError::BrowserClosed { .. }))
            && crate::preview::closed_browser_for(
                &self.settings.get(),
                &source.url,
                source.cookie_source.as_ref(),
            )
            .is_some()
    }

    /// Whether automatic scheduled checks can check `source` right now.
    fn is_source_eligible_for_schedule(&self, source: &StoredSource) -> bool {
        let watched = self.settings.get().watched;
        !self.is_effectively_disabled(source, &watched)
            && !source.is_dormant(watched.dormant_after_days)
            && self.queue.site_wait(&source.url).is_none()
            && !crate::pixiv_warning::holds(&source.url)
            && !self.waits_for_browser(source)
    }

    /// Queues any overdue eligible sources for background checking. Returns how many were queued.
    pub(crate) fn run_scheduled_due(&self) -> usize {
        let settings = self.settings.get();
        if settings.paused.watched {
            return 0;
        }
        let global_schedule = settings.watched.schedule.checked();
        let Ok(sources) = self.store.sources() else {
            return 0;
        };
        let now = now_seconds();
        let local_secs = local_time::local_seconds_of_day();
        let checking = lock(&self.checking).clone();
        let due: Vec<StoredSource> = sources
            .into_iter()
            .filter(|source| {
                if checking.contains(&source.id) || !self.is_source_eligible_for_schedule(source) {
                    return false;
                }
                let effective =
                    schedule::resolve_source_schedule(global_schedule, source.schedule_override);
                if !effective.is_enabled() {
                    return false;
                }
                if matches!(effective, WatchedSchedule::Auto { .. }) {
                    let samples = self.samples_for(source.id);
                    schedule::is_source_overdue_with_samples(
                        effective,
                        &samples,
                        source.last_checked_at,
                        now,
                        local_secs,
                        source.woken_at,
                    )
                } else {
                    schedule::is_source_overdue(effective, source.last_checked_at, now, local_secs)
                }
            })
            .collect();
        if due.is_empty() {
            return 0;
        }
        let mut queued = 0;
        for source in &due {
            lock(&self.scheduled_batch).pending.insert(source.id);
            if self.ask_check(source) {
                queued += 1;
            } else {
                lock(&self.scheduled_batch).pending.remove(&source.id);
            }
        }
        if queued > 0 {
            debug_log::write(
                Area::Watched,
                format_args!("Scheduled check started for {queued} source(s)"),
            );
            self.notify_scheduled();
        }
        queued
    }

    fn samples_for(&self, source_id: i64) -> Vec<schedule::PostTimestampSample> {
        self.store
            .items(source_id)
            .map(|items| post_samples_of(&items))
            .unwrap_or_default()
    }

    /// How long the scheduler thread should wait before polling again (clamped to `schedule::POLL_STEP` so sleep/wake
    /// jumps and settings changes are noticed cleanly).
    fn next_scheduler_wait(&self) -> Duration {
        let settings = self.settings.get();
        if settings.paused.watched {
            return schedule::POLL_STEP;
        }
        let global_schedule = settings.watched.schedule.checked();
        let Ok(sources) = self.store.sources() else {
            return schedule::POLL_STEP;
        };
        let now = now_seconds();
        let local_secs = local_time::local_seconds_of_day();
        let mut earliest: Option<i64> = None;
        for source in &sources {
            if !self.is_source_eligible_for_schedule(source) {
                continue;
            }
            let effective =
                schedule::resolve_source_schedule(global_schedule, source.schedule_override);
            if !effective.is_enabled() {
                continue;
            }
            let samples = if matches!(effective, WatchedSchedule::Auto { .. }) {
                self.samples_for(source.id)
            } else {
                Vec::new()
            };
            let info = schedule::evaluate_source_schedule(
                global_schedule,
                source.schedule_override,
                &samples,
                source.check_times(),
                false,
                now,
                local_secs,
            );
            if let Some(at) = info.next_check_at {
                earliest = Some(earliest.map_or(at, |prev| prev.min(at)));
            }
        }
        let Some(next_at) = earliest else {
            return schedule::POLL_STEP;
        };
        let secs_left = u64::try_from(next_at.saturating_sub(now)).unwrap_or(0);
        Duration::from_secs(secs_left.max(1)).min(schedule::POLL_STEP)
    }

    /// Starts the background scheduler thread once. After startup (or PC wake from sleep), waits `settle` before
    /// running overdue checks. Exits when `WatchedSources` is dropped.
    pub fn start_scheduler(self: &Arc<Self>, settle: Duration) {
        if self.scheduler_started.swap(true, Ordering::SeqCst) {
            return;
        }
        let weak = Arc::downgrade(self);
        let wake = Arc::clone(&self.scheduler_wake);
        let _ = thread::Builder::new()
            .name("watched-scheduler".to_owned())
            .spawn(move || {
                let mut settle_until = (!settle.is_zero()).then(|| Instant::now() + settle);
                loop {
                    let wait_dur = {
                        let Some(sources) = weak.upgrade() else {
                            return;
                        };
                        if let Some(deadline) = settle_until {
                            let now = Instant::now();
                            if now < deadline {
                                deadline.saturating_duration_since(now).min(schedule::POLL_STEP)
                            } else {
                                settle_until = None;
                                sources.run_scheduled_due();
                                sources.next_scheduler_wait()
                            }
                        } else {
                            sources.run_scheduled_due();
                            sources.next_scheduler_wait()
                        }
                    };
                    let (stopped, condvar) = &*wake;
                    let before_wall = now_seconds();
                    let guard = lock(stopped);
                    if *guard {
                        return;
                    }
                    let (guard, timed_out) = condvar.wait_timeout(guard, wait_dur).unwrap();
                    if *guard {
                        return;
                    }
                    drop(guard);
                    let wall_elapsed = now_seconds().saturating_sub(before_wall);
                    if timed_out.timed_out()
                        && schedule::is_wake_jump(wall_elapsed, wait_dur)
                        && !settle.is_zero()
                    {
                        debug_log::write(
                            Area::Watched,
                            format_args!(
                                "System wake detected ({wall_elapsed}s elapsed); settling scheduled checks"
                            ),
                        );
                        settle_until = Some(Instant::now() + settle);
                    }
                }
            });
    }

    /// Check Now: reads the source again, on its site's checks' thread, after the checks on that site before it.
    pub fn check(&self, id: i64) -> Result<(), WatchedError> {
        let source = self.store.source(id)?.ok_or(WatchedError::NotFound)?;
        if self.ask_check(&source) {
            self.notify();
        }
        Ok(())
    }

    /// Check All: reads each of these sources again, those on one site one after the other in the order given, after
    /// the checks on that site before them, and those on different sites side by side. A source removed meanwhile, or
    /// already waiting for its check, is left out.
    pub fn check_many(&self, ids: &[i64]) -> Result<(), WatchedError> {
        let watched_settings = self.settings.get().watched;
        let watched: HashMap<i64, StoredSource> = self
            .store
            .sources()?
            .into_iter()
            .filter(|source| !self.is_effectively_disabled(source, &watched_settings))
            .map(|source| (source.id, source))
            .collect();
        let mut asked = false;
        for source in ids.iter().filter_map(|id| watched.get(id)) {
            asked |= self.ask_check(source);
        }
        if asked {
            self.notify();
        }
        Ok(())
    }

    /// Checks again the sources whose last check waited for `browser` to be open for its sign-in
    /// (`PreviewError::BrowserClosed`).
    pub fn browser_connected(&self, browser: Option<&str>) {
        let waited: Vec<i64> = self
            .store
            .sources()
            .unwrap_or_default()
            .into_iter()
            .filter(|source| {
                matches!(&source.last_error, Some(PreviewError::BrowserClosed { browser: wanted })
                    if same_browser(Some(wanted), browser))
            })
            .map(|source| source.id)
            .collect();
        if !waited.is_empty() {
            let _ = self.check_many(&waited);
        }
    }

    /// Whether a source is set to use `browser`'s sign-in.
    pub fn uses_sign_ins_of(&self, browser: CookiesBrowser) -> bool {
        self.store
            .sources()
            .unwrap_or_default()
            .iter()
            .any(|source| {
                source.cookie_source.as_ref().and_then(|own| own.browser) == Some(browser)
            })
    }

    /// Puts a source's check on its site's checks' thread, starting that thread for the site's first check, unless the
    /// check waits there already. Whether it was put there.
    fn ask_check(&self, source: &StoredSource) -> bool {
        if !lock(&self.checking).insert(source.id) {
            return false;
        }
        {
            let mut wave = lock(&self.check_wave);
            if wave.started_at.is_none() {
                wave.started_at = Some(Instant::now());
            }
        }
        let mut threads = lock(&self.to_check);
        let sender = threads.entry(check_site(&source.url)).or_insert_with(|| {
            let (sender, receiver) = mpsc::channel();
            let sources = self.this.clone();
            thread::spawn(move || run_checks(&sources, &receiver));
            sender
        });
        let _ = sender.send(source.id);
        true
    }

    /// Download Selected: queues the picked items with the source's folder and preset, and skips the new ones of
    /// `skipped` (the picker's other items, among those it shows). How many were queued.
    pub fn download(
        &self,
        id: i64,
        picked: &[ItemKey],
        skipped: &[ItemKey],
    ) -> Result<usize, WatchedError> {
        self.download_with_qualities(id, picked, skipped, &[])
    }

    /// Download Selected with per-item quality choices when the resolved preset is `Ask Every Time`.
    pub fn download_with_qualities(
        &self,
        id: i64,
        picked: &[ItemKey],
        skipped: &[ItemKey],
        qualities: &[ItemQuality],
    ) -> Result<usize, WatchedError> {
        let source = self.store.source(id)?.ok_or(WatchedError::NotFound)?;
        let items = self.store.items(id)?;
        let picked: HashSet<&ItemKey> = picked.iter().collect();
        let settings = self.settings.get();
        let download_folder = settings.downloads.resolved_folder();
        let picks: Vec<QueuePick> = items
            .iter()
            .filter(|item| picked.contains(&ItemKey::of(&item.video)))
            .map(|item| {
                self.pick_for(
                    &source,
                    &item.video,
                    &download_folder,
                    quality_for(qualities, &item.video),
                )
            })
            .collect();
        let added = self
            .queue
            .add_many(picks, Some(queue_source(&source)))
            .map_err(|error| WatchedError::Queue { error })?;
        let queued: Vec<ItemKey> = picked.iter().map(|&key| key.clone()).collect();
        self.store.set_state(id, &queued, ItemState::Queued)?;
        let skipped: HashSet<&ItemKey> =
            skipped.iter().filter(|key| !picked.contains(key)).collect();
        self.store
            .set_state(id, &new_among(&items, &skipped), ItemState::Skipped)?;
        self.notify();
        Ok(added)
    }

    /// All New Items' Download Selected: queues the picked items of every source's new ones, each with its own
    /// source's folder and preset, and skips the new ones of `skipped`. An item two sources found is queued once, from
    /// the first source added, and leaves both (including any source still holding it as locked); one skipped is
    /// skipped in every source that has it. How many were queued.
    pub fn download_new(
        &self,
        picked: &[ItemKey],
        skipped: &[ItemKey],
    ) -> Result<usize, WatchedError> {
        self.download_new_with_qualities(picked, skipped, &[])
    }

    /// All New Items' Download Selected with per-item quality choices for `Ask Every Time` items.
    pub fn download_new_with_qualities(
        &self,
        picked: &[ItemKey],
        skipped: &[ItemKey],
        qualities: &[ItemQuality],
    ) -> Result<usize, WatchedError> {
        let picked: HashSet<&ItemKey> = picked.iter().collect();
        let skipped: HashSet<&ItemKey> =
            skipped.iter().filter(|key| !picked.contains(key)).collect();
        let settings = self.settings.get();
        let download_folder = settings.downloads.resolved_folder();
        let mut queued_here = HashSet::new();
        let mut added = 0;
        let sources = self.store.sources()?;
        let mut per_source = Vec::with_capacity(sources.len());
        for source in sources {
            if self.is_effectively_disabled(&source, &settings.watched) {
                continue;
            }
            let items = self.store.items(source.id)?;
            let mut picks = Vec::new();
            let mut taken = Vec::new();
            for item in items.iter().filter(|item| item.state == ItemState::New) {
                let key = ItemKey::of(&item.video);
                if !picked.contains(&key) {
                    continue;
                }
                if queued_here.insert(key.clone()) {
                    picks.push(self.pick_for(
                        &source,
                        &item.video,
                        &download_folder,
                        quality_for(qualities, &item.video),
                    ));
                }
                taken.push(key);
            }
            if !picks.is_empty() {
                added += self
                    .queue
                    .add_many(picks, Some(queue_source(&source)))
                    .map_err(|error| WatchedError::Queue { error })?;
            }
            self.store.set_state(source.id, &taken, ItemState::Queued)?;
            self.store
                .set_state(source.id, &new_among(&items, &skipped), ItemState::Skipped)?;
            per_source.push((source.id, items));
        }
        if !queued_here.is_empty() {
            for (source_id, items) in per_source {
                let locked_taken: Vec<ItemKey> = items
                    .iter()
                    .filter(|item| item.state == ItemState::Locked)
                    .map(|item| ItemKey::of(&item.video))
                    .filter(|key| queued_here.contains(key))
                    .collect();
                if !locked_taken.is_empty() {
                    self.store
                        .set_state(source_id, &locked_taken, ItemState::Queued)?;
                }
            }
        }
        self.notify();
        Ok(added)
    }

    /// Requires Subscription's Download Selected across sources: queues each picked locked item once from the first
    /// source that has it, and marks it queued across every source holding it as locked or new. Unticked locked items
    /// stay under Requires Subscription. How many were queued.
    pub fn download_locked(&self, picked: &[ItemKey]) -> Result<usize, WatchedError> {
        self.download_locked_with_qualities(picked, &[])
    }

    /// All New Items' Requires Subscription Download Selected with per-item quality choices.
    pub fn download_locked_with_qualities(
        &self,
        picked: &[ItemKey],
        qualities: &[ItemQuality],
    ) -> Result<usize, WatchedError> {
        let picked: HashSet<&ItemKey> = picked.iter().collect();
        let settings = self.settings.get();
        let download_folder = settings.downloads.resolved_folder();
        let mut queued_here = HashSet::new();
        let mut added = 0;
        let sources = self.store.sources()?;
        let mut per_source = Vec::with_capacity(sources.len());
        for source in sources {
            if self.is_effectively_disabled(&source, &settings.watched) {
                continue;
            }
            let items = self.store.items(source.id)?;
            let mut picks = Vec::new();
            let mut taken = Vec::new();
            for item in items.iter().filter(|item| item.state == ItemState::Locked) {
                let key = ItemKey::of(&item.video);
                if !picked.contains(&key) {
                    continue;
                }
                if queued_here.insert(key.clone()) {
                    picks.push(self.pick_for(
                        &source,
                        &item.video,
                        &download_folder,
                        quality_for(qualities, &item.video),
                    ));
                    taken.push(key);
                }
            }
            if !picks.is_empty() {
                added += self
                    .queue
                    .add_many(picks, Some(queue_source(&source)))
                    .map_err(|error| WatchedError::Queue { error })?;
            }
            if !taken.is_empty() {
                self.store.set_state(source.id, &taken, ItemState::Queued)?;
            }
            per_source.push((source.id, items));
        }
        if !queued_here.is_empty() {
            for (source_id, items) in per_source {
                let remaining: Vec<ItemKey> = items
                    .iter()
                    .filter(|item| matches!(item.state, ItemState::Locked | ItemState::New))
                    .map(|item| ItemKey::of(&item.video))
                    .filter(|key| queued_here.contains(key))
                    .collect();
                if !remaining.is_empty() {
                    self.store
                        .set_state(source_id, &remaining, ItemState::Queued)?;
                }
            }
        }
        self.notify();
        Ok(added)
    }

    /// Skip Selected inside a source's Requires Subscription: moves these locked items to `Skipped`.
    pub fn skip_locked(&self, id: i64, keys: &[ItemKey]) -> Result<(), WatchedError> {
        let items = self.store.items(id)?;
        let keys: HashSet<&ItemKey> = keys.iter().collect();
        self.store
            .set_state(id, &locked_among(&items, &keys), ItemState::Skipped)?;
        self.notify();
        Ok(())
    }

    /// Skip Selected inside All New Items' Requires Subscription tab: moves these locked items to `Skipped` in every
    /// source that still holds them as locked.
    pub fn skip_locked_all(&self, keys: &[ItemKey]) -> Result<(), WatchedError> {
        let watched = self.settings.get().watched;
        let keys: HashSet<&ItemKey> = keys.iter().collect();
        for source in self.store.sources()? {
            if self.is_effectively_disabled(&source, &watched) {
                continue;
            }
            let items = self.store.items(source.id)?;
            let to_skip = locked_among(&items, &keys);
            if !to_skip.is_empty() {
                self.store
                    .set_state(source.id, &to_skip, ItemState::Skipped)?;
            }
        }
        self.notify();
        Ok(())
    }

    /// Skip All: these items of the source (what its picker shows) become skipped, those still new.
    pub fn skip(&self, id: i64, keys: &[ItemKey]) -> Result<(), WatchedError> {
        let items = self.store.items(id)?;
        let keys: HashSet<&ItemKey> = keys.iter().collect();
        self.store
            .set_state(id, &new_among(&items, &keys), ItemState::Skipped)?;
        self.notify();
        Ok(())
    }

    /// The items the source watching the listing at `page` keeps as skipped, for that listing's picker in Pending,
    /// which starts them unticked as its own Skipped Before does. None when no source watches it.
    pub fn skipped_at(&self, page: &str) -> Result<Vec<ItemKey>, WatchedError> {
        self.skipped_at_in(page, None)
    }

    /// Like `skipped_at`, matching a specific `(page, cookie_source)` watched source when `cookie_source` is given.
    pub fn skipped_at_in(
        &self,
        page: &str,
        cookie_source: Option<&CookieSource>,
    ) -> Result<Vec<ItemKey>, WatchedError> {
        let source = cookie_source.cloned().and_then(CookieSource::normalized);
        let found = if source.is_some() {
            self.store.find_by_url_and_source(page, source.as_ref())?
        } else {
            self.store.find_by_url(page)?
        };
        let Some(id) = found else {
            return Ok(Vec::new());
        };
        Ok(self
            .store
            .items(id)?
            .iter()
            .filter(|item| item.state == ItemState::Skipped)
            .map(|item| ItemKey::of(&item.video))
            .collect())
    }

    /// The listing at `page` was downloaded from in Pending's picker, these items left unticked: those still new
    /// become skipped in the source watching it, as Download in its own picker does. Nothing when no source watches it.
    pub fn skip_at(&self, page: &str, keys: &[ItemKey]) -> Result<(), WatchedError> {
        self.skip_at_in(page, None, keys)
    }

    /// Like `skip_at`, matching a specific `(page, cookie_source)` watched source when `cookie_source` is given.
    pub fn skip_at_in(
        &self,
        page: &str,
        cookie_source: Option<&CookieSource>,
        keys: &[ItemKey],
    ) -> Result<(), WatchedError> {
        let source = cookie_source.cloned().and_then(CookieSource::normalized);
        let found = if source.is_some() {
            self.store.find_by_url_and_source(page, source.as_ref())?
        } else {
            self.store.find_by_url(page)?
        };
        match found {
            Some(id) => self.skip(id, keys),
            None => Ok(()),
        }
    }

    /// All New Items' Skip All: these items (what it shows) become skipped in every enabled source where they're still new.
    pub fn skip_new(&self, keys: &[ItemKey]) -> Result<(), WatchedError> {
        let watched = self.settings.get().watched;
        let keys: HashSet<&ItemKey> = keys.iter().collect();
        for source in self.store.sources()? {
            if self.is_effectively_disabled(&source, &watched) {
                continue;
            }
            let items = self.store.items(source.id)?;
            self.store
                .set_state(source.id, &new_among(&items, &keys), ItemState::Skipped)?;
        }
        self.notify();
        Ok(())
    }

    /// How many new items wait across every enabled source, for the sidebar's count.
    pub fn new_count(&self) -> usize {
        let watched = self.settings.get().watched;
        self.list().map_or(0, |sources| {
            sources
                .iter()
                .filter(|source| !source.disabled && !watched.is_site_disabled(&source.site_name))
                .map(|source| source.new_items.len())
                .sum()
        })
    }

    /// Resolves the preset a video from a watched source starts with: explicit `preset_id`, else a matching rule,
    /// else the default preset. Posts and file host links have no preset.
    fn resolve_preset_id(&self, preset_id: Option<&str>, video: &VideoInfo) -> Option<String> {
        (video.post.is_none() && video.files.is_none()).then(|| {
            preset_id
                .filter(|id| self.presets.get(id).is_some())
                .map(str::to_owned)
                .or_else(|| {
                    let rules = self.settings.get().rules.list;
                    rules::start_preset(&rules, video, None, |id| self.presets.get(id).is_some())
                        .map(|picked| picked.preset_id)
                })
                .unwrap_or_else(|| self.presets.overview().default_id)
        })
    }

    fn resolves_to_ask(&self, preset_id: Option<&str>, video: &VideoInfo) -> bool {
        self.resolve_preset_id(preset_id, video)
            .and_then(|id| self.presets.get(&id))
            .is_some_and(|preset| preset.is_ask())
    }

    /// Fills a watched source's Save In template for `video` inside `download_folder`.
    fn resolve_folder_template(
        &self,
        template: &str,
        preset_id: Option<&str>,
        video: &VideoInfo,
        download_folder: &Path,
    ) -> String {
        let preset = preset_id.and_then(|id| self.presets.get(id));
        let file_types = self.settings.get().file_types;
        fill_folder_template(
            template,
            video,
            preset.as_ref(),
            &file_types,
            download_folder,
        )
    }

    /// A download of `video` from `source`: its folder, beating the rules, with their placeholders filled, and its
    /// preset, else the one a rule picks, else the default. A post or a file host's files have no preset.
    fn pick_for(
        &self,
        source: &StoredSource,
        video: &VideoInfo,
        download_folder: &Path,
        quality: Option<QualitySelection>,
    ) -> QueuePick {
        let preset_id = self.resolve_preset_id(source.preset_id.as_deref(), video);
        let folder = source.folder.as_deref().map(|template| {
            self.resolve_folder_template(template, preset_id.as_deref(), video, download_folder)
        });
        QueuePick {
            video: video.clone(),
            preset_id,
            overwrite: false,
            folder,
            clip_range: quality.as_ref().and_then(|q| q.clip_range),
            exact_cut: quality.as_ref().is_some_and(|q| q.exact_cut),
            quality,
        }
    }

    /// Resolves a live Save In folder preview for a watched source or a listing being watched (`WatchForm`), using a
    /// real item from the source (or rules/download folder when `folder` is blank). Returns `None` when no item exists.
    pub fn preview_folder(
        &self,
        request: WatchedFolderPreviewRequest,
    ) -> Result<Option<WatchedFolderPreview>, WatchedError> {
        let (video, sample_index, sample_count) = if let Some(id) = request.source_id {
            match self.store.sample_item(id, request.sample_index)? {
                Some(found) => found,
                None => return Ok(None),
            }
        } else if let Some(video) = request.sample_video {
            (video, 0, 1)
        } else {
            return Ok(None);
        };
        let preset_id = blank_to_none(request.preset_id);
        let resolved_preset_id = self.resolve_preset_id(preset_id.as_deref(), &video);
        let destination = if let Some(template) = blank_to_none(request.folder) {
            let download_folder = self.settings.get().downloads.resolved_folder();
            let folder = self.resolve_folder_template(
                &template,
                resolved_preset_id.as_deref(),
                &video,
                &download_folder,
            );
            Destination {
                folder,
                source: DestinationSource::Chosen,
                folder_override: None,
                picked_mismatch: None,
            }
        } else {
            let preset = resolved_preset_id
                .as_deref()
                .and_then(|id| self.presets.get(id));
            self.queue.destination(&video, preset.as_ref(), None)
        };
        Ok(Some(WatchedFolderPreview {
            destination,
            sample_title: video.title,
            sample_uploader: video.uploader,
            sample_account: video.account,
            sample_count,
            sample_index,
        }))
    }

    /// Whether the pick downloads its video again with the preset of its latest download, so its file replaces the one
    /// made then.
    fn replaces_its_download(&self, pick: &QueuePick) -> bool {
        let Some(preset) = pick
            .preset_id
            .as_deref()
            .and_then(|id| self.presets.get(id))
        else {
            return false;
        };
        self.history
            .last_download(&pick.video.site, &pick.video.video_id)
            .ok()
            .flatten()
            .is_some_and(|last| last.preset == preset.name)
    }

    /// Saves manual picker ticks (`picked`) for items in `bucket`, syncing matching items across watched sources and
    /// notifying the UI.
    pub fn set_picked(
        &self,
        bucket: WatchedPickerBucket,
        changes: &[WatchedTickChange],
    ) -> Result<(), WatchedError> {
        if changes.is_empty() {
            return Ok(());
        }
        self.store.set_picked(bucket.item_state(), changes)?;
        self.notify();
        Ok(())
    }

    /// Reads a source and keeps what's new, returning `(new_items_added, failed)`. Runs on its site's checks' thread.
    fn run_check_with_status(&self, id: i64) -> (usize, bool) {
        let Ok(Some(source)) = self.store.source(id) else {
            return (0, false);
        };
        let started = Instant::now();
        debug_log::write(Area::Watched, format_args!("Checking {}", source.url));
        self.listener.progress(&WatchedProgressEvent {
            id,
            progress: Some(ListingProgress::Connecting),
        });
        let mut scanned_count = 0_usize;
        let mut early_stop = false;
        let mut rate_limited = false;
        let outcome = self.known_items(id).and_then(|known| {
            let is_known = |item: &listing::ListedItem| self.is_known(&known, item);
            // Where the check can stop: past what it knows, as `keep_new` takes it. A playlist is read whole.
            let reached = |found: &Listing| {
                found.kind != ListingKind::Playlist
                    && listing::before_known_ground(found.items.iter(), |item| is_known(item))
                        .reached_known
            };
            let read = match self.queue.site_wait(&source.url) {
                Some(wait) => {
                    rate_limited = true;
                    Err(PreviewError::TooManyRequests {
                        detail: String::new(),
                        site: Some(wait.site),
                        until: Some(wait.until),
                    })
                }
                None => self.reader.read_with_progress(
                    &source.url,
                    source.cookie_source.as_ref(),
                    &CancelToken::new(),
                    &reached,
                    &|progress| {
                        self.listener.progress(&WatchedProgressEvent {
                            id,
                            progress: Some(progress),
                        });
                    },
                ),
            };
            match read {
                Ok(found) => {
                    self.queue.site_worked(&source.url);
                    scanned_count = found.items.len();
                    early_stop = found.kind != ListingKind::Playlist
                        && listing::before_known_ground(found.items.iter(), |item| is_known(item))
                            .reached_known;
                    let _ = self
                        .store
                        .set_resolved_cookies(id, found.resolved_cookies.as_ref());
                    self.keep_new(&source, &found, &known, |item| is_known(item))
                }
                Err(PreviewError::TooManyRequests { detail, .. }) => {
                    rate_limited = true;
                    let wait = self.queue.slow_down(&source.url);
                    Err(PreviewError::TooManyRequests {
                        detail,
                        site: wait.as_ref().map(|wait| wait.site.clone()),
                        until: wait.map(|wait| wait.until),
                    })
                }
                Err(error) => Err(error),
            }
        });
        let elapsed = debug_log::format_elapsed(started.elapsed());
        let (new_found, failed) = match &outcome {
            Ok(count) => {
                let known_count = scanned_count.saturating_sub(*count);
                debug_log::write(
                    Area::Watched,
                    format_args!(
                        "Checked {} in {elapsed}: {scanned_count} scanned, {count} new, {known_count} known{}",
                        source.url,
                        if early_stop { " (early-stop)" } else { "" }
                    ),
                );
                (*count, false)
            }
            Err(error) => {
                debug_log::write(
                    Area::Watched,
                    format_args!(
                        "Couldn't check {} after {elapsed}{}: {}",
                        source.url,
                        if rate_limited { " (rate-limited)" } else { "" },
                        debug_log::described(error)
                    ),
                );
                (0, true)
            }
        };
        self.listener
            .progress(&WatchedProgressEvent { id, progress: None });
        let error = outcome.err();
        let waits = matches!(error, Some(PreviewError::BrowserClosed { .. }));
        let _ = match &error {
            Some(waiting) if waits => self.store.set_waiting(id, waiting),
            error => self.store.set_checked(id, now_seconds(), error.as_ref()),
        };
        (new_found, failed && !waits)
    }

    /// The items a source has met, by key, with their current state and whether their stored metadata is locked.
    fn known_items(&self, id: i64) -> Result<HashMap<ItemKey, (ItemState, bool)>, PreviewError> {
        Ok(self
            .store
            .items(id)
            .map_err(storage_failure)?
            .iter()
            .map(|item| {
                (
                    ItemKey::of(&item.video),
                    (item.state, item.video.is_locked()),
                )
            })
            .collect())
    }

    /// Whether a check counts an item as seen before: the history or the queue has it, or the source met it (except
    /// a previously locked item that is now unlocked, so checks keep reading until unlocked items are refreshed).
    fn is_known(
        &self,
        known: &HashMap<ItemKey, (ItemState, bool)>,
        item: &listing::ListedItem,
    ) -> bool {
        if self.downloaded_or_queued(&item.video) {
            return true;
        }
        match known.get(&ItemKey::of(&item.video)) {
            Some((ItemState::Locked, _)) => item.video.is_locked(),
            Some(_) => true,
            None => false,
        }
    }

    /// Clears already-waiting `New` Pixiv items matching the current banned tags list, marking them `Seen` so
    /// future checks don't re-add them. Returns how many items were cleared.
    pub fn apply_pixiv_banned_tags(&self) -> Result<usize, WatchedError> {
        let banned = self.settings.get().downloads.pixiv_banned_tags;
        if banned.is_empty() {
            return Ok(0);
        }
        let mut cleared = 0_usize;
        for source in self.store.sources()? {
            let keys: Vec<ItemKey> = self
                .store
                .items(source.id)?
                .into_iter()
                .filter(|item| {
                    item.state == ItemState::New
                        && crate::pixiv_tags::is_banned(&item.video, &banned)
                })
                .map(|item| ItemKey::of(&item.video))
                .collect();
            if !keys.is_empty() {
                self.store.set_state(source.id, &keys, ItemState::Seen)?;
                cleared += keys.len();
            }
        }
        if cleared > 0 {
            debug_log::write(
                Area::Watched,
                format_args!("Filtered {cleared} unread Pixiv items matching banned tags"),
            );
            self.notify();
        }
        Ok(cleared)
    }

    /// Stores the items of `found` that aren't known (`is_known`), as `Locked` or `New` (or `Seen` if matching Pixiv
    /// banned tags), refreshes previously locked items that are now open (`New`, `Seen` if banned, or `Queued` if
    /// already downloaded/queued, and refreshes `video` on unlocked `Skipped` items), and updates the source's name
    /// and picture as the listing has them now.
    fn keep_new(
        &self,
        source: &StoredSource,
        found: &Listing,
        known: &HashMap<ItemKey, (ItemState, bool)>,
        is_known: impl Fn(&listing::ListedItem) -> bool,
    ) -> Result<usize, PreviewError> {
        let banned = self.settings.get().downloads.pixiv_banned_tags;
        let mut refreshes = Vec::new();
        let mut refreshed_keys = HashSet::new();
        for item in &found.items {
            let key = ItemKey::of(&item.video);
            if !refreshed_keys.insert(key.clone()) {
                continue;
            }
            match known.get(&key) {
                Some((ItemState::Locked, _)) if !item.video.is_locked() => {
                    let state = if self.downloaded_or_queued(&item.video) {
                        ItemState::Queued
                    } else if crate::pixiv_tags::is_banned(&item.video, &banned) {
                        ItemState::Seen
                    } else {
                        ItemState::New
                    };
                    refreshes.push((
                        item.video.clone(),
                        item.approximate_date.clone(),
                        Some(state),
                    ));
                }
                Some((ItemState::Skipped, true)) if !item.video.is_locked() => {
                    refreshes.push((item.video.clone(), item.approximate_date.clone(), None));
                }
                _ => {}
            }
        }
        let new = if found.kind == ListingKind::Playlist {
            // A playlist is often oldest first, so it's compared whole.
            found.items.iter().filter(|item| !is_known(item)).collect()
        } else {
            listing::before_known_ground(found.items.iter(), |item| is_known(item)).new
        };
        let now = now_seconds();
        let mut seen = HashSet::new();
        let items: Vec<StoredItem> = new
            .into_iter()
            .filter(|item| {
                let key = ItemKey::of(&item.video);
                !known.contains_key(&key) && seen.insert(key)
            })
            .enumerate()
            .map(|(position, item)| StoredItem {
                video: item.video.clone(),
                approximate_date: item.approximate_date.clone(),
                state: if item.video.is_locked() {
                    ItemState::Locked
                } else if crate::pixiv_tags::is_banned(&item.video, &banned) {
                    ItemState::Seen
                } else {
                    ItemState::New
                },
                first_seen_at: now,
                position: i64::try_from(position).unwrap_or(i64::MAX),
                picked: None,
            })
            .collect();
        let filtered_banned = items
            .iter()
            .filter(|item| item.state == ItemState::Seen)
            .count();
        debug_log::write(
            Area::Watched,
            format_args!(
                "{} lists {} items, {} of them new{}",
                source.url,
                found.items.len(),
                items.len().saturating_sub(filtered_banned),
                if filtered_banned > 0 {
                    format!(" ({filtered_banned} filtered by banned Pixiv tags)")
                } else {
                    String::new()
                }
            ),
        );
        self.store
            .refresh_items(source.id, &refreshes)
            .map_err(storage_failure)?;
        let pictured: Vec<&VideoInfo> = found
            .items
            .iter()
            .map(|item| &item.video)
            .chain(&found.also_read)
            .filter(|video| video.thumbnail_url.is_some())
            .collect();
        self.store
            .add_pictures(source.id, &pictured)
            .map_err(storage_failure)?;
        let new_found = items
            .iter()
            .filter(|item| item.state == ItemState::New)
            .count()
            + refreshes
                .iter()
                .filter(|(_, _, state)| *state == Some(ItemState::New))
                .count();
        if new_found > 0 || items.iter().any(|item| item.state != ItemState::Seen) {
            self.store
                .set_found(source.id, now)
                .map_err(storage_failure)?;
        }
        self.store
            .insert_items(
                source.id,
                &items,
                &found.title,
                found.thumbnail_url.as_deref(),
            )
            .map_err(storage_failure)?;
        Ok(new_found)
    }

    fn downloaded_or_queued(&self, video: &VideoInfo) -> bool {
        self.queue.contains(&video.site, &video.video_id)
            || self
                .history
                .last_download(&video.site, &video.video_id)
                .ok()
                .flatten()
                .is_some()
    }

    fn present(
        &self,
        source: StoredSource,
        items: Vec<StoredItem>,
        checking: bool,
        downloaded_count: u32,
    ) -> WatchedSource {
        let watched = self.settings.get().watched.checked();
        let disabled = self.is_effectively_disabled(&source, &watched);
        let dormant = source.is_dormant(watched.dormant_after_days);
        let quiet_since = source.quiet_since();
        let samples = post_samples_of(&items);
        let schedule_info = schedule::evaluate_source_schedule(
            watched.schedule,
            source.schedule_override,
            &samples,
            source.check_times(),
            disabled || dormant,
            now_seconds(),
            local_time::local_seconds_of_day(),
        );
        let latest_post = items
            .iter()
            .filter_map(|item| {
                item.video
                    .upload_date
                    .as_ref()
                    .or(item.approximate_date.as_ref())
            })
            .max()
            .cloned();
        let mut new_items = Vec::new();
        let mut locked_items = Vec::new();
        let mut skipped_items = Vec::new();
        for item in items {
            let list = match item.state {
                ItemState::New => &mut new_items,
                ItemState::Locked => &mut locked_items,
                ItemState::Skipped => &mut skipped_items,
                ItemState::Queued | ItemState::Seen => continue,
            };
            list.push(WatchedItem {
                last_download: self
                    .history
                    .last_download(&item.video.site, &item.video.video_id)
                    .ok()
                    .flatten(),
                in_queue: self.queue.contains(&item.video.site, &item.video.video_id),
                video: item.video,
                approximate_date: item.approximate_date,
                first_seen_at: item.first_seen_at,
                picked: item.picked,
            });
        }
        WatchedSource {
            id: source.id,
            url: source.url,
            kind: source.kind,
            name: source.name,
            custom_name: source.custom_name,
            site_name: source.site_name,
            thumbnail_url: source.thumbnail_url,
            picture: source.picture,
            folder: source.folder,
            preset_id: source.preset_id,
            new_items_start: source.new_items_start,
            unpack: source.unpack,
            added_at: source.added_at,
            last_checked_at: source.last_checked_at,
            last_error: source.last_error,
            checking,
            downloaded_count,
            latest_post,
            new_items,
            locked_items,
            skipped_items,
            disabled: source.disabled,
            pinned: source.pinned,
            dormant,
            quiet_since,
            cookie_source: source.cookie_source,
            resolved_cookies: source.resolved_cookies,
            schedule_override: source.schedule_override,
            schedule_info,
        }
    }

    /// The creators, channels and accounts in Feeds, disabled ones too, as `listing::creator_of` names them.
    pub fn followed_creators(&self) -> HashSet<String> {
        lock(&self.followed).clone()
    }

    /// Whether the creators followed changed since this was last called.
    fn note_followed(&self) -> bool {
        let Ok(addresses) = self.store.addresses() else {
            return false;
        };
        let followed: HashSet<String> = addresses
            .iter()
            .flat_map(|(url, handle)| {
                let by_handle = handle.as_deref().and_then(listing::youtube_creator);
                listing::creator_of(url).into_iter().chain(by_handle)
            })
            .collect();
        let mut kept = lock(&self.followed);
        let changed = *kept != followed;
        *kept = followed;
        changed
    }

    fn notify(&self) {
        if self.note_followed() {
            self.listener.followed_changed();
        }
        if let Ok(sources) = self.list() {
            self.listener.changed(&sources);
        }
    }

    fn notify_scheduled(&self) {
        if let Ok(sources) = self.list() {
            self.listener.changed_scheduled(&sources);
        }
    }
}

/// The watched sources' own choices that the queue asks when a download runs (`SourceChoices`), read from the
/// database alone, so the queue can have them before the watched sources open.
pub struct WatchedChoices {
    store: WatchedStore,
}

impl WatchedChoices {
    pub fn new(database: Arc<Database>) -> Self {
        Self {
            store: WatchedStore::new(database),
        }
    }
}

impl SourceChoices for WatchedChoices {
    /// The Unpack Archives of the watched source whose page the download was picked from: from its card, from All New
    /// Items, or from its list in the preview card. `None` once it's no longer watched, or when it can't be read.
    fn unpacking(&self, source: &QueueSource) -> Option<RuleUnpacking> {
        self.store
            .unpacking_of_in(&source.url, source.cookie_source.as_ref())
            .ok()
            .flatten()
    }

    fn folder_template(&self, source: &QueueSource) -> Option<String> {
        self.store
            .source_by_url_and_source(&source.url, source.cookie_source.as_ref())
            .ok()
            .flatten()
            .and_then(|watched| watched.folder)
    }

    fn preset_id(&self, source: &QueueSource) -> Option<String> {
        self.store
            .source_by_url_and_source(&source.url, source.cookie_source.as_ref())
            .ok()
            .flatten()
            .and_then(|watched| watched.preset_id)
    }
}

/// Fills a watched source's `Save In` template for `video` inside `download_folder`.
pub(crate) fn fill_folder_template(
    template: &str,
    video: &VideoInfo,
    preset: Option<&crate::presets::Preset>,
    file_types: &[crate::file_types::FileType],
    download_folder: &Path,
) -> String {
    let subject = RuleSubject {
        video,
        preset,
        file_types,
        known_size: None,
    };
    rules::filled_folder(template, &subject, download_folder)
        .display()
        .to_string()
}

/// A check that couldn't read or keep the source's items, as the check's failure.
fn quality_for(qualities: &[ItemQuality], video: &VideoInfo) -> Option<QualitySelection> {
    qualities
        .iter()
        .find(|item| item.site == video.site && item.video_id == video.video_id)
        .map(|item| item.quality.clone())
}

fn storage_failure(error: WatchedError) -> PreviewError {
    PreviewError::Failed {
        detail: error.to_string(),
    }
}

/// A site's checks' thread: one of its sources at a time, in the order asked, while the sources exist.
fn run_checks(sources: &Weak<WatchedSources>, receiver: &Receiver<i64>) {
    while let Ok(id) = receiver.recv() {
        let Some(sources) = sources.upgrade() else {
            return;
        };
        let (found, failed) = sources.run_check_with_status(id);
        let wave_summary = {
            let mut checking = lock(&sources.checking);
            checking.remove(&id);
            let done = checking.is_empty();
            let mut wave = lock(&sources.check_wave);
            wave.sources += 1;
            wave.new_items += found;
            if failed {
                wave.failed += 1;
            }
            if done {
                let completed = std::mem::take(&mut *wave);
                (completed.sources > 1).then_some(completed)
            } else {
                None
            }
        };
        if let Some(wave) = wave_summary {
            let elapsed = wave.started_at.map_or_else(
                || "0 ms".to_owned(),
                |start| debug_log::format_elapsed(start.elapsed()),
            );
            debug_log::write(
                Area::Watched,
                format_args!(
                    "Check wave finished in {elapsed}: {} sources, {} new items, {} failed",
                    wave.sources, wave.new_items, wave.failed
                ),
            );
        }
        let (from_schedule, summary) = {
            let mut batch = lock(&sources.scheduled_batch);
            let from_schedule = batch.pending.remove(&id);
            let summary = if from_schedule {
                if found > 0 {
                    batch.new_items += found;
                    batch.sources_with_new += 1;
                }
                if batch.pending.is_empty() {
                    let done = ScheduledCheckSummary {
                        new_items: batch.new_items,
                        sources: batch.sources_with_new,
                    };
                    batch.new_items = 0;
                    batch.sources_with_new = 0;
                    Some(done)
                } else {
                    None
                }
            } else {
                None
            };
            (from_schedule, summary)
        };
        if from_schedule {
            sources.notify_scheduled();
        } else {
            sources.notify();
        }
        if let Some(summary) = summary.filter(|summary| summary.new_items > 0) {
            sources.listener.scheduled_found(summary);
        }
    }
}

/// The site whose checks' thread checks the source at `url`: the key the queue's waits use (`sites::site_of`), so a
/// site's pacing and "too many requests" wait hold across its sources (x.com and twitter.com are one site). A link
/// without a site goes on the thread of those without one.
fn check_site(url: &str) -> String {
    sites::site_of(url).map(|site| site.key).unwrap_or_default()
}

/// The source a download from a watched source is queued with, so the Queue shows it with the others picked from it.
fn queue_source(source: &StoredSource) -> QueueSource {
    QueueSource {
        url: source.url.clone(),
        kind: source.kind,
        name: source.shown_name().to_owned(),
        site_name: source.site_name.clone(),
        thumbnail_url: source.thumbnail_url.clone(),
        cookie_source: source.cookie_source.clone(),
    }
}

/// The keys of `items` that are still new and among `keys`, so a skip never touches one queued, locked or seen
/// meanwhile.
fn new_among(items: &[StoredItem], keys: &HashSet<&ItemKey>) -> Vec<ItemKey> {
    items_in_state_among(items, ItemState::New, keys)
}

/// The keys of `items` that are locked and among `keys`.
fn locked_among(items: &[StoredItem], keys: &HashSet<&ItemKey>) -> Vec<ItemKey> {
    items_in_state_among(items, ItemState::Locked, keys)
}

fn items_in_state_among(
    items: &[StoredItem],
    state: ItemState,
    keys: &HashSet<&ItemKey>,
) -> Vec<ItemKey> {
    items
        .iter()
        .filter(|item| item.state == state)
        .map(|item| ItemKey::of(&item.video))
        .filter(|key| keys.contains(key))
        .collect()
}

fn blank_to_none(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn post_samples_of(items: &[StoredItem]) -> Vec<schedule::PostTimestampSample> {
    items
        .iter()
        .map(|item| schedule::PostTimestampSample {
            upload_date: item.video.upload_date.clone(),
            approximate_date: item.approximate_date.clone(),
            first_seen_at: item.first_seen_at,
        })
        .collect()
}

fn now_seconds() -> i64 {
    crate::site_limits::now_ms() / 1000
}
