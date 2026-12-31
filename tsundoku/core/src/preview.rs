//! The preview card's content: what a link is (metadata.rs for yt-dlp, gallery.rs for gallery-dl, hosts for the file
//! hosts Tsundoku reads itself, listing.rs for a channel, playlist or account) and when it was last downloaded
//! (history.rs).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use reqwest::StatusCode;
use reqwest::header::{CONTENT_DISPOSITION, CONTENT_TYPE, LOCATION};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::browsers::{self, CookieAttribution, CookieAuth, CookieLookup, CookieSource};
use crate::cancel::CancelToken;
use crate::database::Database;
use crate::debug_log::{self, Area};
use crate::downloads::DownloadQueue;
use crate::gallery::{self, GalleryTools};
use crate::history::{History, PastDownload};
use crate::hosts::{self, Host};
use crate::listing::saved::{self, PendingListings, SavedPendingListing, SavedTicks};
use crate::listing::skipped::SkippedItems;
use crate::listing::{self, Found, Listing, ListingMore, ListingProgress, MoreItems, MoreRead};
use crate::metadata::{
    self, DirectDetails, FetchTools, Fetched, FileContents, PreviewError, VideoInfo,
};
use crate::mirrors;
use crate::passwords::{self, Password};
use crate::patreon;
use crate::pending::LinkReader;
use crate::pixiv_account;
use crate::remote_zip;
use crate::rules;
use crate::settings::{CookiesBrowser, Settings, SettingsStore};
use crate::short_links::{self, ShortLink};
use crate::sites;
use crate::sync::lock;
use crate::tools::{ToolCacheFolder, ToolId, ToolManager};
use crate::watched::ItemKey;

/// What the preview card shows for a link: one video or post, or what a channel, playlist or account holds.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum LinkPreview {
    Video(Box<VideoPreview>),
    /// Its items marked with what the history and the queue have (`listing::mark`). Boxed, as `Video`, since a
    /// listing is much bigger than the enum's other variant.
    Listing {
        listing: Box<Listing>,
        /// The items left unticked when its picker last downloaded from it (`listing::skipped`), and those the source
        /// watching it skipped: its picker starts them unticked, among the items listed now or later.
        skipped: Vec<ItemKey>,
    },
    /// The link matched an item already in Pending or Downloads and was folded into its mirror list.
    FoldedMirror(mirrors::FoldedMirror),
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct VideoPreview {
    pub video: VideoInfo,
    /// The latest download of this video, when it was downloaded before.
    pub last_download: Option<PastDownload>,
    /// The video is in the download queue and not done yet.
    pub in_queue: bool,
    /// yt-dlp ran without Deno, so YouTube may have offered fewer formats.
    pub missing_js_runtime: bool,
    /// Alternate mirrors and alias URLs known for this item.
    #[serde(default)]
    pub mirrors: Vec<mirrors::MirrorEntry>,
}

/// What reading a listing's next items tells the preview card as it goes (`PreviewService::fetch_more`).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum MoreEvent {
    /// The next items read, marked as a listing's are.
    Items { batch: Box<MoreItems> },
    /// Live status while listing the next batch or waiting between pages.
    Progress { progress: ListingProgress },
    /// The site lists no more for now (X's limit on an account's lists): the read waits until the site answers again,
    /// then goes on by itself. What was listed stays.
    Paused {
        /// The site's name ("X").
        site: String,
        /// In milliseconds since 1970.
        #[ts(type = "number")]
        until: i64,
    },
    /// The wait is over: it reads on.
    Resumed,
}

/// Shared services needed by `PreviewService` when fetching or refreshing listings.
#[derive(Clone, Copy)]
pub struct PreviewDeps<'a> {
    pub tools: &'a ToolManager,
    pub history: &'a History,
    pub queue: &'a DownloadQueue,
}

/// Optional parameters accepted by the `preview_link` Tauri command.
#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PreviewParams {
    pub password: Option<String>,
    #[ts(type = "number | null")]
    pub pending_id: Option<i64>,
    #[serde(default)]
    pub cookie_source: Option<CookieSource>,
}

/// Fetches previews one at a time: starting one cancels the one before, so only the latest link is ever shown. A
/// listing's next items (`fetch_more`) are read one read at a time too, and a new preview cancels them. What a Pending
/// link's picker loads is kept (`listing::saved::PendingListings`), so reopening it after a restart carries on from
/// disk.
#[derive(Debug, Default)]
pub struct PreviewService {
    current: Mutex<Option<CancelToken>>,
    /// The listing's next items being read, if any.
    more: Mutex<Option<CancelToken>>,
    /// How many items the listing holds being read, if any (`count_more`).
    counting: Mutex<Option<CancelToken>>,
    /// What Pending links' pickers loaded, or `None` to keep nothing.
    pending_listings: Option<PendingListings>,
    /// What listings' pickers left unticked when they downloaded, or `None` to keep nothing.
    skipped: Option<SkippedItems>,
    /// The listing the preview card most recently showed, for `attach_pending_listing` when reading discovered it was
    /// a listing after `fetch` started.
    shown: Mutex<Option<Listing>>,
    /// Separate cancellation token for format introspection (`video_formats`) so opening the quality modal does not
    /// cancel a preview or listing load.
    formats: Mutex<Option<CancelToken>>,
}

impl PreviewService {
    /// A service that keeps nothing of what listings' pickers load.
    pub fn new() -> Self {
        Self::default()
    }

    /// A service that keeps what Pending links' pickers load, and what listings skip, in the database.
    pub fn keeping_listings(database: Arc<Database>) -> Self {
        Self {
            pending_listings: Some(PendingListings::new(Arc::clone(&database))),
            skipped: Some(SkippedItems::new(database)),
            ..Self::default()
        }
    }

    /// A listing's picker downloaded what was ticked (`picked`), and left `skipped` unticked: the listing at
    /// `listing` (its page) keeps those skipped, for its picker to start them unticked the next time.
    pub fn record_skipped(
        &self,
        listing: &str,
        skipped: &[ItemKey],
        picked: &[ItemKey],
    ) -> Result<(), PreviewError> {
        let Some(store) = &self.skipped else {
            return Ok(());
        };
        store
            .record(listing, skipped, picked, now_seconds())
            .map_err(|error| PreviewError::Failed {
                detail: error.to_string(),
            })
    }

    /// Reads what `text` links to (see `read_with_tools`), asks the history whether it was downloaded before, and the
    /// queue whether it's in it. A site that answered "too many requests" isn't read until its wait ends
    /// (`DownloadQueue::site_wait`), and an answer of that kind starts one. A link that needs a password is read with
    /// `password`, the one the person typed, or else the one the history keeps for the link, so Download Again never
    /// asks twice, then with the ones Tsundoku knows (`passwords::read_trying`) before the person is asked. The one
    /// that opened it is kept for its download (`KnownPasswords::keep_for_download`), which the card can't give it,
    /// and for its site's next links while Save Past Passwords is on. A listing comes with what its picker loaded
    /// before (`with_saved`), or as that alone while its site lists no more for now.
    pub fn fetch(
        &self,
        deps: PreviewDeps<'_>,
        text: &str,
        password: Option<Password>,
        pending_id: Option<i64>,
    ) -> Result<LinkPreview, PreviewError> {
        self.fetch_with_progress(deps, text, password, pending_id, None, None, &|_| {})
    }

    /// As `fetch`, streaming granular listing progress via `on_progress` and optionally overriding the browser
    /// cookie source (`cookie_source`) or manually picked rule (`rule_id`).
    #[expect(clippy::too_many_arguments)]
    pub fn fetch_with_progress(
        &self,
        deps: PreviewDeps<'_>,
        text: &str,
        password: Option<Password>,
        pending_id: Option<i64>,
        cookie_source: Option<&CookieSource>,
        rule_id: Option<&str>,
        on_progress: &(dyn Fn(ListingProgress) + Sync),
    ) -> Result<LinkPreview, PreviewError> {
        let PreviewDeps {
            tools,
            history,
            queue,
        } = deps;
        let link = metadata::normalize_link(text).ok_or(PreviewError::InvalidLink)?;
        let typed = password.is_some();
        let own = password.or_else(|| history.password_for_link(&link).ok().flatten());
        let explicit_source = cookie_source.cloned().and_then(CookieSource::normalized);
        let cancel = self.begin_fetch();
        let started = Instant::now();
        debug_log::write(
            Area::Preview,
            format_args!(
                "{link} reading{}",
                if typed {
                    " with the password typed on the card"
                } else {
                    ""
                }
            ),
        );
        let fetched = match queue.site_wait(&link) {
            Some(_) => Err(PreviewError::too_many_requests(String::new())),
            None => {
                let settings = queue.settings_snapshot();
                let rule_source = rule_cookie_source(&settings, &link, rule_id);
                passwords::read_trying(
                    own,
                    typed,
                    || queue.passwords().for_link(&link),
                    &cancel,
                    |password| {
                        read_for_preview(
                            tools,
                            CookieContext {
                                choice: settings.downloads.cookies_browser,
                                site_sources: &settings.downloads.site_cookie_sources,
                                rule_source: rule_source.as_ref(),
                                explicit_source: explicit_source.as_ref(),
                            },
                            Some(DirectReadContext {
                                settings: &settings,
                                rule_id,
                            }),
                            &link,
                            password,
                            None,
                            &cancel,
                            on_progress,
                        )
                    },
                )
                .map(|(found, opened)| {
                    if let Some(password) = opened {
                        queue.passwords().remember(&link, &password);
                        if let Found::One(fetched) = &found {
                            let video = &fetched.video;
                            queue.passwords().keep_for_download(
                                &video.site,
                                &video.video_id,
                                password,
                            );
                        }
                    }
                    found
                })
            }
        };
        let fetched = match fetched {
            Ok(Found::Listing(listing)) => {
                if let (Some(store), Some(id)) = (&self.pending_listings, pending_id)
                    && store.save(id, &listing, now_seconds()).is_ok()
                {
                    cache_listing_avatar(&listing, false);
                }
                Ok(Found::Listing(listing))
            }
            Err(PreviewError::ListingPaused { site }) => pending_id
                .and_then(|id| self.pending_listings.as_ref()?.load(id).ok().flatten())
                .map(|(listing, _)| Found::Listing(listing))
                .ok_or(PreviewError::ListingPaused { site }),
            other => other,
        };
        let elapsed = debug_log::format_elapsed(started.elapsed());
        match &fetched {
            Ok(Found::One(fetched)) => debug_log::write(
                Area::Preview,
                format_args!(
                    "{link} read in {elapsed}: {}",
                    debug_log::described_video(&fetched.video)
                ),
            ),
            Ok(Found::Listing(listing)) => debug_log::write(
                Area::Preview,
                format_args!(
                    "{link} read in {elapsed}: a channel, playlist or account, {} items listed",
                    listing.items.len()
                ),
            ),
            Err(error) => debug_log::write(
                Area::Preview,
                format_args!(
                    "{link} couldn't read it after {elapsed}: {}",
                    debug_log::described(error)
                ),
            ),
        }
        if self.finish_fetch(&cancel) {
            *lock(&self.shown) = match &fetched {
                Ok(Found::Listing(listing)) => Some(listing.clone()),
                _ => None,
            };
        }
        let fetched = fetched.map_err(|error| with_site_wait(error, queue, &link))?;
        queue.site_worked(&link);
        let mut preview = preview_of(fetched, history, queue)?;
        if let (LinkPreview::Listing { listing, skipped }, Some(store)) =
            (&mut preview, &self.skipped)
        {
            // Without them if they can't be read: the picker then ticks every new item.
            *skipped = store.of(&listing.url).unwrap_or_default();
        }
        Ok(preview)
    }

    /// Saves the listing most recently fetched by `fetch` (for example a short link or unknown-site playlist) under
    /// `pending_id` once `add_link_to_pick` gives it an ID.
    pub fn attach_pending_listing(&self, pending_id: i64) -> Result<bool, PreviewError> {
        let Some(store) = &self.pending_listings else {
            return Ok(false);
        };
        let Some(listing) = lock(&self.shown).take() else {
            return Ok(false);
        };
        store
            .save(pending_id, &listing, now_seconds())
            .map_err(preview_failed)?;
        cache_listing_avatar(&listing, false);
        Ok(true)
    }

    /// Opens a Pending link's saved listing from disk with zero network calls, freshly marking items against the
    /// history, queue, and skipped items.
    pub fn open_pending_listing(
        &self,
        history: &History,
        queue: &DownloadQueue,
        pending_id: i64,
    ) -> Result<Option<SavedPendingListing>, PreviewError> {
        let Some(store) = &self.pending_listings else {
            return Ok(None);
        };
        let Some((mut listing, ticks)) = store.load(pending_id).map_err(preview_failed)? else {
            return Ok(None);
        };
        listing::mark(
            &mut listing,
            |site, id| history.last_download(site, id),
            |site, id| queue.contains(site, id),
        )
        .map_err(preview_failed)?;
        let skipped = self
            .skipped
            .as_ref()
            .and_then(|store| store.of(&listing.url).ok())
            .unwrap_or_default();
        Ok(Some(SavedPendingListing {
            listing,
            skipped,
            ticks,
        }))
    }

    /// Fetches the newest page of a Pending link's listing from the site and merges it on top of any saved older
    /// items without losing them or the user's manual ticks.
    pub fn refresh_pending_listing(
        &self,
        deps: PreviewDeps<'_>,
        pending_id: i64,
        text: &str,
    ) -> Result<SavedPendingListing, PreviewError> {
        self.refresh_pending_listing_with_progress(deps, pending_id, text, None, None, &|_| {})
    }

    /// As `refresh_pending_listing`, streaming granular listing progress via `on_progress`.
    pub fn refresh_pending_listing_with_progress(
        &self,
        deps: PreviewDeps<'_>,
        pending_id: i64,
        text: &str,
        cookie_source: Option<&CookieSource>,
        rule_id: Option<&str>,
        on_progress: &(dyn Fn(ListingProgress) + Sync),
    ) -> Result<SavedPendingListing, PreviewError> {
        let PreviewDeps {
            tools,
            history,
            queue,
        } = deps;
        let link = metadata::normalize_link(text).ok_or(PreviewError::InvalidLink)?;
        let explicit_source = cookie_source.cloned().and_then(CookieSource::normalized);
        let cancel = self.begin_fetch();
        debug_log::write(Area::Preview, format_args!("{link} refreshing listing"));
        let found = match queue.site_wait(&link) {
            Some(_) => Err(PreviewError::too_many_requests(String::new())),
            None => {
                let settings = queue.settings_snapshot();
                let rule_source = rule_cookie_source(&settings, &link, rule_id);
                read_for_preview(
                    tools,
                    CookieContext {
                        choice: settings.downloads.cookies_browser,
                        site_sources: &settings.downloads.site_cookie_sources,
                        rule_source: rule_source.as_ref(),
                        explicit_source: explicit_source.as_ref(),
                    },
                    Some(DirectReadContext {
                        settings: &settings,
                        rule_id,
                    }),
                    &link,
                    None,
                    None,
                    &cancel,
                    on_progress,
                )
            }
        };
        let _ = self.finish_fetch(&cancel);
        let found = found.map_err(|error| with_site_wait(error, queue, &link))?;
        queue.site_worked(&link);
        let fresh = match found {
            Found::Listing(listing) => listing,
            Found::One(_) => return Err(listing::not_listable(&link)),
        };
        let (mut listing, ticks) = if let Some(store) = &self.pending_listings {
            let (merged, ticks) = match store.load(pending_id).map_err(preview_failed)? {
                Some((existing, ticks)) => (saved::merge_refresh(fresh, existing), ticks),
                None => (fresh, None),
            };
            store
                .save(pending_id, &merged, now_seconds())
                .map_err(preview_failed)?;
            if let Some(previews) = crate::preview_thumbnails::previews() {
                previews.cancel_listing(pending_id);
            }
            cache_listing_avatar(&merged, true);
            (merged, ticks)
        } else {
            (fresh, None)
        };
        listing::mark(
            &mut listing,
            |site, id| history.last_download(site, id),
            |site, id| queue.contains(site, id),
        )
        .map_err(preview_failed)?;
        let skipped = self
            .skipped
            .as_ref()
            .and_then(|store| store.of(&listing.url).ok())
            .unwrap_or_default();
        Ok(SavedPendingListing {
            listing,
            skipped,
            ticks,
        })
    }

    /// Saves manual picker ticks for a Pending link.
    pub fn save_pending_ticks(
        &self,
        pending_id: i64,
        ticks: &SavedTicks,
    ) -> Result<(), PreviewError> {
        let Some(store) = &self.pending_listings else {
            return Ok(());
        };
        store.save_ticks(pending_id, ticks).map_err(preview_failed)
    }

    /// Drops any saved listing for `pending_id` so the next preview fetches cleanly under its current container.
    pub fn forget_pending_listing(&self, pending_id: i64) -> Result<(), PreviewError> {
        let Some(store) = &self.pending_listings else {
            return Ok(());
        };
        store.remove(pending_id).map_err(preview_failed)
    }

    /// Reads the items after those a listing on the preview card has (`more`): the next ones for Load More, on until
    /// enough new ones for Load New, or all the rest for Load All (`read`), handing each batch to `on_event` with its
    /// items marked as `fetch` marks a listing's, and keeping them on disk for Pending links (`pending_id`).
    /// Starting it stops the read before; a site that asked to slow down isn't read until its wait ends, and Load All
    /// stops once a download from the site starts such a wait (`listing::read_more`). A site that lists only so far
    /// at a time (X) is waited for instead: `on_event` is told until when, and when it reads on.
    pub fn fetch_more(
        &self,
        deps: PreviewDeps<'_>,
        more: &ListingMore,
        read: MoreRead,
        pending_id: Option<i64>,
        on_event: &(dyn Fn(MoreEvent) + Sync),
    ) -> Result<(), PreviewError> {
        let PreviewDeps {
            tools,
            history,
            queue,
        } = deps;
        let link = more.link.as_str();
        let cancel = CancelToken::new();
        if let Some(previous) = lock(&self.more).replace(cancel.clone()) {
            previous.cancel();
        }
        let site = listing::shown_site(link);
        let settings = queue.settings_snapshot();
        let answer = match queue.site_wait(link) {
            Some(_) => Err(PreviewError::too_many_requests(String::new())),
            None => read_more_with_tools(
                tools,
                &settings,
                None,
                more,
                read,
                &cancel,
                &mut |mut batch| {
                    listing::mark_items(
                        &mut batch.items,
                        |site, id| history.last_download(site, id),
                        |site, id| queue.contains(site, id),
                    )
                    .map_err(preview_failed)?;
                    let more_to_come = batch.more.is_some();
                    let new = batch
                        .items
                        .iter()
                        .filter(|item| item.last_download.is_none() && !item.in_queue)
                        .count();
                    if let (Some(store), Some(id)) = (&self.pending_listings, pending_id) {
                        // Not kept if it fails: the picker has the batch all the same.
                        let _ = store.add_batch(id, &batch, now_seconds());
                    }
                    on_event(MoreEvent::Items {
                        batch: Box::new(batch),
                    });
                    match queue.site_wait(link) {
                        Some(_) if more_to_come => {
                            Err(PreviewError::too_many_requests(String::new()))
                        }
                        _ => Ok(u32::try_from(new).unwrap_or(u32::MAX)),
                    }
                },
                &|until| {
                    on_event(match until {
                        Some(until) => MoreEvent::Paused {
                            site: site.clone(),
                            until,
                        },
                        None => MoreEvent::Resumed,
                    });
                },
                &|progress| on_event(MoreEvent::Progress { progress }),
            ),
        };
        {
            let mut current = lock(&self.more);
            if current.as_ref().is_some_and(|token| token.is_same(&cancel)) {
                *current = None;
            }
        }
        answer.map_err(|error| with_site_wait(error, queue, link))?;
        queue.site_worked(link);
        Ok(())
    }

    /// How many items a listing on the preview card holds in all, when its first read didn't say and another read can
    /// (`listing::count_more`), for Load All to say how many it would list. A site that asked to slow down isn't read
    /// until its wait ends. Starting it stops the count before; a new preview stops it too.
    pub fn count_more(
        &self,
        tools: &ToolManager,
        queue: &DownloadQueue,
        more: &ListingMore,
        pending_id: Option<i64>,
    ) -> Result<Option<u32>, PreviewError> {
        let link = more.link.as_str();
        let cancel = CancelToken::new();
        if let Some(previous) = lock(&self.counting).replace(cancel.clone()) {
            previous.cancel();
        }
        let answer = match queue.site_wait(link) {
            Some(_) => Err(PreviewError::too_many_requests(String::new())),
            None => {
                let settings = queue.settings_snapshot();
                let explicit_source = more.effective_cookie_source();
                let rule_source = rule_cookie_source(&settings, link, None);
                let set = LinkTools::new(
                    tools,
                    CookieContext {
                        choice: settings.downloads.cookies_browser,
                        site_sources: &settings.downloads.site_cookie_sources,
                        rule_source: rule_source.as_ref(),
                        explicit_source: explicit_source.as_ref(),
                    },
                    link,
                );
                set.open()?;
                listing::count_more(&set.videos(true, None), more, &cancel)
            }
        };
        {
            let mut current = lock(&self.counting);
            if current.as_ref().is_some_and(|token| token.is_same(&cancel)) {
                *current = None;
            }
        }
        let answer = answer.map_err(|error| with_site_wait(error, queue, link))?;
        queue.site_worked(link);
        if let (Some(total), Some(store), Some(id)) = (answer, &self.pending_listings, pending_id) {
            let _ = store.set_total(id, total);
        }
        Ok(answer)
    }

    /// Stops the preview being fetched, if any, the listing's next items being read, and its count.
    pub fn cancel(&self) {
        if let Some(current) = lock(&self.current).take() {
            current.cancel();
        }
        self.cancel_more();
        self.cancel_counting();
    }

    /// Stops the listing's next items being read, if any (`fetch_more`), keeping what was read.
    pub fn cancel_more(&self) {
        if let Some(more) = lock(&self.more).take() {
            more.cancel();
        }
    }

    /// Stops the listing's count being read, if any (`count_more`).
    fn cancel_counting(&self) {
        if let Some(counting) = lock(&self.counting).take() {
            counting.cancel();
        }
    }

    /// Stops any in-flight format list read (`video_formats`).
    pub fn cancel_formats(&self) {
        if let Some(formats) = lock(&self.formats).take() {
            formats.cancel();
        }
    }

    /// Returns cached format choices for `video` when present (and `refresh` is false), or fetches fresh format data
    /// from `yt-dlp --dump-single-json`. Posts, file-host links, and direct browser files return an empty list.
    pub fn video_formats(
        &self,
        deps: PreviewDeps<'_>,
        video: &VideoInfo,
        password: Option<&Password>,
        cookie_source: Option<&CookieSource>,
        rule_id: Option<&str>,
        refresh: bool,
    ) -> Result<crate::formats::VideoFormats, PreviewError> {
        if video.post.is_some() || video.files.is_some() || video.direct.is_some() {
            return Ok(crate::formats::VideoFormats::default());
        }
        if !refresh
            && let Some(cached) = crate::formats::get(&video.site, &video.video_id)
            && (!cached.video_streams.is_empty() || !cached.audio_streams.is_empty())
        {
            return Ok(cached);
        }
        let link = metadata::normalize_link(&video.url).ok_or(PreviewError::InvalidLink)?;
        let cancel = CancelToken::new();
        if let Some(previous) = lock(&self.formats).replace(cancel.clone()) {
            previous.cancel();
        }
        let settings = deps.queue.settings_snapshot();
        let explicit_source = cookie_source.cloned().and_then(CookieSource::normalized);
        let rule_source = rule_cookie_source(&settings, &link, rule_id);
        let cookies = CookieContext {
            choice: settings.downloads.cookies_browser,
            site_sources: &settings.downloads.site_cookie_sources,
            rule_source: rule_source.as_ref(),
            explicit_source: explicit_source.as_ref(),
        };
        let result = match deps.queue.site_wait(&link) {
            Some(_) => Err(PreviewError::too_many_requests(String::new())),
            None => {
                let set = LinkTools::new(deps.tools, cookies, &link);
                set.open()
                    .and_then(|()| metadata::fetch(&set.videos(true, password), &link, &cancel))
                    .map_err(|error| with_sign_in_state(error, cookies, &link))
            }
        };
        {
            let mut current = lock(&self.formats);
            if current.as_ref().is_some_and(|token| token.is_same(&cancel)) {
                *current = None;
            }
        }
        let fetched = result.map_err(|error| with_site_wait(error, deps.queue, &link))?;
        deps.queue.site_worked(&link);
        let mut formats =
            crate::formats::get(&fetched.video.site, &fetched.video.video_id).unwrap_or_default();
        formats.cached = false;
        Ok(formats)
    }

    fn begin_fetch(&self) -> CancelToken {
        let cancel = CancelToken::new();
        if let Some(previous) = lock(&self.current).replace(cancel.clone()) {
            previous.cancel();
        }
        self.cancel_more();
        self.cancel_counting();
        cancel
    }

    fn finish_fetch(&self, cancel: &CancelToken) -> bool {
        let mut current = lock(&self.current);
        if current.as_ref().is_some_and(|token| token.is_same(cancel)) {
            *current = None;
            true
        } else {
            false
        }
    }
}

fn preview_failed(error: crate::history::HistoryError) -> PreviewError {
    PreviewError::Failed {
        detail: error.to_string(),
    }
}

/// Seconds since 1970.
fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|since| i64::try_from(since.as_secs()).ok())
        .unwrap_or(0)
}

/// A site's "too many requests" with when its wait ends, starting one when none is running (`DownloadQueue::slow_down`),
/// for the preview card to say when to try again.
fn with_site_wait(error: PreviewError, queue: &DownloadQueue, link: &str) -> PreviewError {
    match error {
        PreviewError::TooManyRequests { detail, .. } => {
            let wait = queue.site_wait(link).or_else(|| queue.slow_down(link));
            PreviewError::TooManyRequests {
                detail,
                site: wait.as_ref().map(|wait| wait.site.clone()),
                until: wait.map(|wait| wait.until),
            }
        }
        other => other,
    }
}

/// Reads additional pages of a listing (`Load More` / `Load New` / `Load All`) using `tools` and `settings`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn read_more_with_tools(
    tools: &ToolManager,
    settings: &Settings,
    rule_id: Option<&str>,
    more: &ListingMore,
    read: MoreRead,
    cancel: &CancelToken,
    on_batch: &mut dyn FnMut(MoreItems) -> Result<u32, PreviewError>,
    on_pause: &(dyn Fn(Option<i64>) + Sync),
    on_progress: &(dyn Fn(ListingProgress) + Sync),
) -> Result<(), PreviewError> {
    let link = more.link.as_str();
    let explicit_source = more.effective_cookie_source();
    let rule_source = rule_cookie_source(settings, link, rule_id);
    let cookies = CookieContext {
        choice: settings.downloads.cookies_browser,
        site_sources: &settings.downloads.site_cookie_sources,
        rule_source: rule_source.as_ref(),
        explicit_source: explicit_source.as_ref(),
    };
    let set = LinkTools::new(tools, cookies, link);
    set.open()?;
    listing::read_more(
        &set.videos(true, None),
        &set.images(),
        more,
        read,
        cancel,
        listing::MoreSink {
            on_batch,
            on_pause,
            on_progress,
        },
    )
    .map_err(|error| with_sign_in_state(error, cookies, link))
}

/// Reads links for the pending links as the preview card does, with the tools set up and the cookies Settings picks.
pub struct ToolReader {
    pub tools: Arc<ToolManager>,
    pub settings: Arc<SettingsStore>,
}

impl LinkReader for ToolReader {
    fn read(
        &self,
        link: &str,
        any_page: bool,
        password: Option<&Password>,
        cookie_source: Option<&CookieSource>,
        rule_id: Option<&str>,
        cancel: &CancelToken,
    ) -> Result<Fetched, PreviewError> {
        let settings = self.settings.get();
        let explicit_source = cookie_source.cloned().and_then(CookieSource::normalized);
        let rule_source = rule_cookie_source(&settings, link, rule_id);
        read_with_tools(
            &self.tools,
            CookieContext {
                choice: settings.downloads.cookies_browser,
                site_sources: &settings.downloads.site_cookie_sources,
                rule_source: rule_source.as_ref(),
                explicit_source: explicit_source.as_ref(),
            },
            Some(DirectReadContext {
                settings: &settings,
                rule_id,
            }),
            link,
            any_page,
            password,
            cancel,
        )
    }

    fn read_with_mirrors(
        &self,
        link: &str,
        any_page: bool,
        password: Option<&Password>,
        cookie_source: Option<&CookieSource>,
        rule_id: Option<&str>,
        cancel: &CancelToken,
    ) -> (Result<Fetched, PreviewError>, Vec<mirrors::MirrorEntry>) {
        let settings = self.settings.get();
        let explicit_source = cookie_source.cloned().and_then(CookieSource::normalized);
        let rule_source = rule_cookie_source(&settings, link, rule_id);
        read_with_tools_and_mirrors(
            &self.tools,
            CookieContext {
                choice: settings.downloads.cookies_browser,
                site_sources: &settings.downloads.site_cookie_sources,
                rule_source: rule_source.as_ref(),
                explicit_source: explicit_source.as_ref(),
            },
            Some(DirectReadContext {
                settings: &settings,
                rule_id,
            }),
            link,
            any_page,
            password,
            cancel,
        )
    }

    fn read_listing(
        &self,
        link: &str,
        cookie_source: Option<&CookieSource>,
        rule_id: Option<&str>,
        cancel: &CancelToken,
    ) -> Result<Listing, PreviewError> {
        let settings = self.settings.get();
        let explicit_source = cookie_source.cloned().and_then(CookieSource::normalized);
        let rule_source = rule_cookie_source(&settings, link, rule_id);
        match read_for_preview(
            &self.tools,
            CookieContext {
                choice: settings.downloads.cookies_browser,
                site_sources: &settings.downloads.site_cookie_sources,
                rule_source: rule_source.as_ref(),
                explicit_source: explicit_source.as_ref(),
            },
            Some(DirectReadContext {
                settings: &settings,
                rule_id,
            }),
            link,
            None,
            None,
            cancel,
            &|_| {},
        )? {
            Found::Listing(listing) => Ok(listing),
            Found::One(_) => Err(listing::not_listable(link)),
        }
    }

    fn read_more(
        &self,
        more: &ListingMore,
        read: MoreRead,
        rule_id: Option<&str>,
        cancel: &CancelToken,
        on_batch: &mut dyn FnMut(MoreItems) -> Result<u32, PreviewError>,
        on_pause: &(dyn Fn(Option<i64>) + Sync),
        on_progress: &(dyn Fn(ListingProgress) + Sync),
    ) -> Result<(), PreviewError> {
        let settings = self.settings.get();
        read_more_with_tools(
            &self.tools,
            &settings,
            rule_id,
            more,
            read,
            cancel,
            on_batch,
            on_pause,
            on_progress,
        )
    }
}

impl crate::watched::ListingReader for ToolReader {
    /// A watched source's listing, read as the preview card reads it, except that an account stops at what
    /// was seen before (`listing::read_for_check`); anything else is refused as not listable.
    fn read(
        &self,
        url: &str,
        cookie_source: Option<&CookieSource>,
        cancel: &CancelToken,
        reached: &dyn Fn(&Listing) -> bool,
    ) -> Result<Listing, PreviewError> {
        self.read_with_progress(url, cookie_source, cancel, reached, &|_| {})
    }

    fn read_with_progress(
        &self,
        url: &str,
        cookie_source: Option<&CookieSource>,
        cancel: &CancelToken,
        reached: &dyn Fn(&Listing) -> bool,
        on_progress: &(dyn Fn(ListingProgress) + Sync),
    ) -> Result<Listing, PreviewError> {
        let settings = self.settings.get();
        let explicit_source = cookie_source.cloned().and_then(CookieSource::normalized);
        let rule_source = rule_cookie_source(&settings, url, None);
        match read_for_preview(
            &self.tools,
            CookieContext {
                choice: settings.downloads.cookies_browser,
                site_sources: &settings.downloads.site_cookie_sources,
                rule_source: rule_source.as_ref(),
                explicit_source: explicit_source.as_ref(),
            },
            Some(DirectReadContext {
                settings: &settings,
                rule_id: None,
            }),
            url,
            None,
            Some(reached),
            cancel,
            on_progress,
        )? {
            Found::Listing(listing) => Ok(listing),
            Found::One(_) => Err(listing::not_listable(url)),
        }
    }
}

/// Queues a saved Pending listing's avatar for disk caching and optionally schedules a prune after refresh.
fn cache_listing_avatar(listing: &Listing, prune: bool) {
    let Some(previews) = crate::preview_thumbnails::previews() else {
        return;
    };
    if let Some(url) = listing.thumbnail_url.as_deref() {
        previews.cache_soon(url);
    }
    if prune {
        previews.prune_soon();
    }
}

/// The preview card's content for what a link turned out to be: a video or post with whether the history or the queue
/// has it, or a listing with each of its items marked so.
fn preview_of(
    found: Found,
    history: &History,
    queue: &DownloadQueue,
) -> Result<LinkPreview, PreviewError> {
    let history_failed = |error: crate::history::HistoryError| PreviewError::Failed {
        detail: error.to_string(),
    };
    match found {
        Found::One(fetched) => {
            let video = fetched.video;
            let mirrors = fetched.mirrors;
            Ok(LinkPreview::Video(Box::new(VideoPreview {
                last_download: history
                    .last_download_for_video(&video, &mirrors)
                    .map_err(history_failed)?,
                in_queue: queue.contains_video_or_mirror(&video, &mirrors),
                video,
                missing_js_runtime: fetched.missing_js_runtime,
                mirrors,
            })))
        }
        Found::Listing(mut listing) => {
            listing::mark(
                &mut listing,
                |site, id| history.last_download(site, id),
                |site, id| queue.contains(site, id),
            )
            .map_err(history_failed)?;
            Ok(LinkPreview::Listing {
                listing: Box::new(listing),
                skipped: Vec::new(),
            })
        }
    }
}

/// Settings and optional picked rule consulted when deciding whether to auto-peek direct HTTP `.zip` links (`TSUN-130`).
#[derive(Clone, Copy)]
struct DirectReadContext<'a> {
    settings: &'a Settings,
    rule_id: Option<&'a str>,
}

/// Cookie settings and per-item/rule overrides resolved together when running yt-dlp / gallery-dl for a link.
#[derive(Clone, Copy)]
struct CookieContext<'a> {
    choice: Option<CookiesBrowser>,
    site_sources: &'a HashMap<String, CookieSource>,
    rule_source: Option<&'a CookieSource>,
    explicit_source: Option<&'a CookieSource>,
}

impl<'a> CookieContext<'a> {
    fn as_lookup(&self) -> CookieLookup<'a> {
        CookieLookup {
            global_choice: self.choice,
            site_sources: self.site_sources,
            rule_source: self.rule_source,
            explicit_source: self.explicit_source,
        }
    }
}

fn rule_cookie_source(
    settings: &Settings,
    link: &str,
    rule_id: Option<&str>,
) -> Option<CookieSource> {
    rules::cookies_from_link(&settings.rules.list, &settings.file_types.0, link, rule_id)
        .map(|matched| matched.cookies_from)
}

/// The browser whose sign-in reading `link` would use, picked for it or by Settings and Rules, when it's closed
/// (`browsers::closed_browser`).
pub(crate) fn closed_browser_for(
    settings: &Settings,
    link: &str,
    picked: Option<&CookieSource>,
) -> Option<CookiesBrowser> {
    let rule_source = rule_cookie_source(settings, link, None);
    browsers::closed_browser(
        &CookieLookup {
            global_choice: settings.downloads.cookies_browser,
            site_sources: &settings.downloads.site_cookie_sources,
            rule_source: rule_source.as_ref(),
            explicit_source: picked,
        },
        link,
    )
}

/// The tools set up, and the cookies for one link, as the readers take them.
struct LinkTools {
    yt_dlp: Option<PathBuf>,
    deno: Option<PathBuf>,
    ffmpeg: Option<PathBuf>,
    gallery_dl: Option<PathBuf>,
    cookies: Option<CookieAuth>,
    resolved_cookies: Option<CookieAttribution>,
    /// The browser whose sign-in the link uses, while it's closed (`open`).
    closed_browser: Option<CookiesBrowser>,
    caches: Option<ToolCacheFolder>,
}

impl LinkTools {
    fn new(tools: &ToolManager, cookies: CookieContext<'_>, link: &str) -> Self {
        let lookup = cookies.as_lookup();
        let closed_browser = browsers::closed_browser(&lookup, link);
        let resolved = browsers::resolve_cookies(&lookup, link);
        Self {
            closed_browser,
            yt_dlp: tools.executable(ToolId::YtDlp),
            deno: tools.executable(ToolId::Deno),
            ffmpeg: tools.executable(ToolId::Ffmpeg),
            gallery_dl: tools.executable(ToolId::GalleryDl),
            cookies: resolved.as_ref().map(|item| item.auth.clone()),
            resolved_cookies: resolved.and_then(|item| item.attribution),
            caches: tools.cache_folder(),
        }
    }

    /// Refuses to go on without the sign-in of a browser that's closed. Asked just before a tool reads the link, since
    /// what Tsundoku reads itself needs no browser.
    fn open(&self) -> Result<(), PreviewError> {
        match self.closed_browser {
            Some(browser) => Err(PreviewError::BrowserClosed {
                browser: browser.display_name().to_owned(),
            }),
            None => Ok(()),
        }
    }

    /// yt-dlp's, which only reads sites it knows without `any_page` (`FetchTools::any_page`), with the video's
    /// password when the link needs one.
    fn videos<'a>(&'a self, any_page: bool, password: Option<&'a Password>) -> FetchTools<'a> {
        FetchTools {
            yt_dlp: self.yt_dlp.as_deref(),
            deno: self.deno.as_deref(),
            ffmpeg: self.ffmpeg.as_deref(),
            cookies: self.cookies.clone(),
            any_page,
            caches: self.caches.as_ref(),
            password,
        }
    }

    /// gallery-dl's.
    fn images(&self) -> GalleryTools<'_> {
        GalleryTools {
            gallery_dl: self.gallery_dl.as_deref(),
            cookies: self.cookies.clone(),
            caches: self.caches.as_ref(),
        }
    }
}

/// Reads `link` (from `normalize_link`) for a pending link: a file host's itself (`hosts`), any other with the tools
/// that are set up (`read_link`). A channel, playlist or account is refused as `Playlist` without being read: the
/// preview card lists it instead. Without `any_page`, yt-dlp only reads sites it knows (`FetchTools::any_page`). When
/// it needs a signed-in account, the error says which site and whether a browser is signed in to it. `password` opens
/// a link that needs one, a file host's or a video's.
fn read_with_tools(
    tools: &ToolManager,
    cookies: CookieContext<'_>,
    direct_ctx: Option<DirectReadContext<'_>>,
    link: &str,
    any_page: bool,
    password: Option<&Password>,
    cancel: &CancelToken,
) -> Result<Fetched, PreviewError> {
    read_with_tools_and_mirrors(tools, cookies, direct_ctx, link, any_page, password, cancel).0
}

fn read_with_tools_and_mirrors(
    tools: &ToolManager,
    cookies: CookieContext<'_>,
    direct_ctx: Option<DirectReadContext<'_>>,
    link: &str,
    any_page: bool,
    password: Option<&Password>,
    cancel: &CancelToken,
) -> (Result<Fetched, PreviewError>, Vec<mirrors::MirrorEntry>) {
    let followed = match follow(link, cancel) {
        Ok(followed) => followed,
        Err(error) => return (Err(error), Vec::new()),
    };
    let read_one = |candidate: &str| {
        read_single_with_tools(
            tools, cookies, direct_ctx, candidate, any_page, password, cancel,
        )
    };
    if let Some(resolved) = &followed.aggregator {
        return read_aggregator_with(&followed, resolved, cancel, read_one, |error, candidate| {
            followed.explain(with_sign_in_state(error, cookies, candidate))
        });
    }

    let candidate = followed.link.as_str();
    match read_one(candidate) {
        Ok(mut fetched) => {
            let mut aliases = Vec::new();
            if followed.short_link.is_some() {
                mirrors::ensure_mirror(
                    &mut aliases,
                    mirrors::mirror_from_video(&fetched.video, mirrors::MirrorStatus::Ready),
                );
                attach_origin_aliases(&mut aliases, &followed);
            }
            fetched.mirrors = aliases.clone();
            (Ok(fetched), aliases)
        }
        Err(error) => {
            let error = followed.explain(with_sign_in_state(error, cookies, candidate));
            (Err(error), Vec::new())
        }
    }
}

fn read_aggregator_with(
    followed: &Followed,
    resolved: &mirrors::ResolvedMirrors,
    cancel: &CancelToken,
    read_one: impl Fn(&str) -> Result<Fetched, PreviewError>,
    explain_error: impl Fn(PreviewError, &str) -> PreviewError,
) -> (Result<Fetched, PreviewError>, Vec<mirrors::MirrorEntry>) {
    let mut all_mirrors = resolved.mirrors.clone();
    attach_origin_aliases(&mut all_mirrors, followed);
    let candidates: Vec<String> = resolved
        .mirrors
        .iter()
        .filter(|entry| {
            entry.status != mirrors::MirrorStatus::Dead && mirrors::is_supported_mirror(&entry.url)
        })
        .map(|entry| entry.url.clone())
        .collect();
    let mut first_error: Option<PreviewError> = None;
    let mut tried = 0_usize;
    for candidate in candidates {
        if cancel.is_cancelled() {
            return (Err(PreviewError::Cancelled), all_mirrors);
        }
        tried += 1;
        match read_one(&candidate) {
            Ok(mut fetched) => {
                if tried > 1 {
                    debug_log::write(
                        Area::Web,
                        format_args!(
                            "Mirror page {} fell back to {} after {} failed attempt(s)",
                            mirrors::sanitize_url_for_display(&resolved.aggregator_url),
                            mirrors::sanitize_url_for_display(&candidate),
                            tried - 1
                        ),
                    );
                }
                mirrors::ensure_mirror(
                    &mut all_mirrors,
                    mirrors::mirror_from_video(&fetched.video, mirrors::MirrorStatus::Ready),
                );
                if candidate != fetched.video.url {
                    mirrors::set_mirror_status(
                        &mut all_mirrors,
                        &candidate,
                        mirrors::MirrorStatus::Ready,
                        None,
                    );
                }
                fetched.mirrors = all_mirrors.clone();
                return (Ok(fetched), all_mirrors);
            }
            Err(PreviewError::Cancelled) => {
                return (Err(PreviewError::Cancelled), all_mirrors);
            }
            Err(error) => {
                let (status, error_kind) = mirrors::status_from_preview_error(&error);
                mirrors::set_mirror_status(&mut all_mirrors, &candidate, status, Some(error_kind));
                let error = explain_error(error, &candidate);
                if first_error.is_none() {
                    first_error = Some(error.clone());
                }
                if !mirrors::should_auto_fallback(&error) {
                    return (Err(error), all_mirrors);
                }
            }
        }
    }
    let error = first_error.unwrap_or_else(|| PreviewError::NoSupportedMirror {
        site: resolved.site_name.clone(),
        mirrors: resolved
            .mirrors
            .iter()
            .map(|entry| entry.host_name.clone())
            .collect(),
    });
    (Err(error), all_mirrors)
}

fn read_single_with_tools(
    tools: &ToolManager,
    cookies: CookieContext<'_>,
    direct_ctx: Option<DirectReadContext<'_>>,
    link: &str,
    any_page: bool,
    password: Option<&Password>,
    cancel: &CancelToken,
) -> Result<Fetched, PreviewError> {
    if listing::listing_link(link).is_some() {
        return Err(PreviewError::Playlist);
    }
    let set = LinkTools::new(tools, cookies, link);
    // A file host Tsundoku reads itself goes there first, since its domains are exact, unless it leaves the link to
    // the tools.
    // A Patreon post is read through Tsundoku's window first, which says whether it's yt-dlp's.
    let host_read = if patreon::post_id(link).is_some() {
        None
    } else {
        read_host(link, password, cancel)
    };
    let fetched = match host_read {
        Some(read) => read.map(|video| Fetched {
            video,
            missing_js_runtime: false,
            mirrors: Vec::new(),
        }),
        None if patreon::post_id(link).is_some() => read_patreon(
            link,
            cancel,
            hosts::patreon::read_for_preview,
            |link, cancel| {
                set.open()?;
                metadata::fetch(&set.videos(any_page, password), link, cancel)
            },
            from_gallery,
            |mut fetched, links| {
                fetched.video.links = links.to_vec();
                fetched
            },
        ),
        None => {
            set.open()?;
            read_link(
                link,
                cancel,
                |link, cancel| metadata::fetch(&set.videos(any_page, password), link, cancel),
                |link, cancel| gallery::fetch(&set.images(), link, cancel).map(from_gallery),
                set.gallery_dl.is_some(),
            )
        }
    };
    if any_page
        && let Some(skip_media) = match &fetched {
            Ok(item) => direct_probe_mode(&item.video),
            Err(error) => is_direct_fallback_error(error, link).then_some(false),
        }
        && let Some(video) = try_read_direct_file(link, skip_media, direct_ctx, cancel)
    {
        Ok(Fetched {
            video,
            missing_js_runtime: false,
            mirrors: Vec::new(),
        })
    } else {
        fetched
    }
}

/// Reads `link` (from `normalize_link`) for the preview card: as `read_with_tools` does, except that a channel,
/// playlist or account is listed (`listing::read`), and so is another site's playlist that yt-dlp answers with. For a
/// watched source's check, `reached` says when the items read reach what it saw before (`listing::read_for_check`).
#[expect(clippy::too_many_arguments)]
fn read_for_preview(
    tools: &ToolManager,
    cookies: CookieContext<'_>,
    direct_ctx: Option<DirectReadContext<'_>>,
    link: &str,
    password: Option<&Password>,
    reached: Option<&dyn Fn(&Listing) -> bool>,
    cancel: &CancelToken,
    on_progress: &(dyn Fn(ListingProgress) + Sync),
) -> Result<Found, PreviewError> {
    let followed = follow(link, cancel)?;
    if let Some(resolved) = &followed.aggregator {
        let mut all_mirrors = resolved.mirrors.clone();
        attach_origin_aliases(&mut all_mirrors, &followed);
        let candidates: Vec<String> = resolved
            .mirrors
            .iter()
            .filter(|entry| {
                entry.status != mirrors::MirrorStatus::Dead
                    && mirrors::is_supported_mirror(&entry.url)
            })
            .map(|entry| entry.url.clone())
            .collect();
        let mut first_error: Option<PreviewError> = None;
        for candidate in candidates {
            if cancel.is_cancelled() {
                return Err(PreviewError::Cancelled);
            }
            match read_single_for_preview(
                tools,
                cookies,
                direct_ctx,
                &candidate,
                password,
                reached,
                cancel,
                on_progress,
            ) {
                Ok(mut found) => {
                    if let Found::One(fetched) = &mut found {
                        mirrors::ensure_mirror(
                            &mut all_mirrors,
                            mirrors::mirror_from_video(
                                &fetched.video,
                                mirrors::MirrorStatus::Ready,
                            ),
                        );
                        if candidate != fetched.video.url {
                            mirrors::set_mirror_status(
                                &mut all_mirrors,
                                &candidate,
                                mirrors::MirrorStatus::Ready,
                                None,
                            );
                        }
                        fetched.mirrors = all_mirrors;
                    }
                    return Ok(found);
                }
                Err(PreviewError::Cancelled) => return Err(PreviewError::Cancelled),
                Err(error) => {
                    let (status, error_kind) = mirrors::status_from_preview_error(&error);
                    mirrors::set_mirror_status(
                        &mut all_mirrors,
                        &candidate,
                        status,
                        Some(error_kind),
                    );
                    let error = followed.explain(with_sign_in_state(error, cookies, &candidate));
                    if first_error.is_none() {
                        first_error = Some(error.clone());
                    }
                    if !mirrors::should_auto_fallback(&error) {
                        return Err(error);
                    }
                }
            }
        }
        return Err(
            first_error.unwrap_or_else(|| PreviewError::NoSupportedMirror {
                site: resolved.site_name.clone(),
                mirrors: resolved
                    .mirrors
                    .iter()
                    .map(|entry| entry.host_name.clone())
                    .collect(),
            }),
        );
    }

    let link = followed.link.as_str();
    let mut found = read_single_for_preview(
        tools,
        cookies,
        direct_ctx,
        link,
        password,
        reached,
        cancel,
        on_progress,
    )
    .map_err(|error| followed.explain(with_sign_in_state(error, cookies, link)))?;
    if let Found::One(fetched) = &mut found
        && followed.short_link.is_some()
    {
        let mut aliases = Vec::new();
        mirrors::ensure_mirror(
            &mut aliases,
            mirrors::mirror_from_video(&fetched.video, mirrors::MirrorStatus::Ready),
        );
        attach_origin_aliases(&mut aliases, &followed);
        fetched.mirrors = aliases;
    }
    Ok(found)
}

#[expect(clippy::too_many_arguments)]
fn read_single_for_preview(
    tools: &ToolManager,
    cookies: CookieContext<'_>,
    direct_ctx: Option<DirectReadContext<'_>>,
    link: &str,
    password: Option<&Password>,
    reached: Option<&dyn Fn(&Listing) -> bool>,
    cancel: &CancelToken,
    on_progress: &(dyn Fn(ListingProgress) + Sync),
) -> Result<Found, PreviewError> {
    let set = LinkTools::new(tools, cookies, link);
    let host_read = if listing::listing_link(link).is_some() || patreon::post_id(link).is_some() {
        None
    } else {
        read_host(link, password, cancel)
    };
    let found = if let Some(listing_link) = listing::listing_link(link) {
        on_progress(ListingProgress::Connecting);
        set.open()?;
        let (videos, images) = (set.videos(true, None), set.images());
        match reached {
            Some(reached) => listing::read_for_check_with_progress(
                &videos,
                &images,
                &listing_link,
                cancel,
                reached,
                on_progress,
            ),
            None => {
                listing::read_with_progress(&videos, &images, &listing_link, cancel, on_progress)
            }
        }
        .map(Found::Listing)
    } else if let Some(read) = host_read {
        read.map(|video| {
            Found::One(Fetched {
                video,
                missing_js_runtime: false,
                mirrors: Vec::new(),
            })
        })
    } else if patreon::post_id(link).is_some() {
        read_patreon(
            link,
            cancel,
            hosts::patreon::read_for_preview,
            |link, cancel| {
                set.open()?;
                listing::read_any_with_progress(
                    &set.videos(true, password),
                    link,
                    cancel,
                    on_progress,
                )
            },
            |video| Found::One(from_gallery(video)),
            |found, links| match found {
                Found::One(mut fetched) => {
                    fetched.video.links = links.to_vec();
                    Found::One(fetched)
                }
                // A post of several videos or audios, as yt-dlp lists them.
                listed => listed,
            },
        )
    } else {
        set.open()?;
        read_link(
            link,
            cancel,
            |link, cancel| {
                listing::read_any_with_progress(
                    &set.videos(true, password),
                    link,
                    cancel,
                    on_progress,
                )
            },
            |link, cancel| {
                gallery::fetch(&set.images(), link, cancel)
                    .map(|video| Found::One(from_gallery(video)))
            },
            set.gallery_dl.is_some(),
        )
    };
    let mut found = if let Some(skip_media) = match &found {
        Ok(Found::One(item)) => direct_probe_mode(&item.video),
        Ok(Found::Listing(_)) => None,
        Err(error) => is_direct_fallback_error(error, link).then_some(false),
    } && let Some(video) =
        try_read_direct_file(link, skip_media, direct_ctx, cancel)
    {
        Ok(Found::One(Fetched {
            video,
            missing_js_runtime: false,
            mirrors: Vec::new(),
        }))
    } else {
        found
    }?;
    if let Found::Listing(listing) = &mut found {
        listing.resolved_cookies = set.resolved_cookies.clone();
        if let Some(more) = &mut listing.more
            && more.cookie_source.is_none()
        {
            more.cookie_source = cookies.explicit_source.cloned();
        }
    }
    Ok(found)
}

/// Returns `Some(skip_media)` when a tool result came from an unspecific direct extractor that should be upgraded
/// into a direct HTTP file if probing confirms one (`skip_media` keeps video/audio links on `yt-dlp`).
fn direct_probe_mode(video: &VideoInfo) -> Option<bool> {
    if video.site.eq_ignore_ascii_case("directlink") {
        Some(false)
    } else if video.site.eq_ignore_ascii_case("generic")
        && video.best_height.is_none()
        && video.duration_seconds.is_none()
    {
        Some(true)
    } else {
        None
    }
}

fn is_direct_fallback_error(error: &PreviewError, _link: &str) -> bool {
    matches!(
        error,
        PreviewError::UnsupportedSite | PreviewError::NoVideo { .. } | PreviewError::ImagesNotSetUp
    )
}

fn is_web_or_text_type(media_type: &str) -> bool {
    media_type.starts_with("text/")
        || matches!(
            media_type,
            "application/json"
                | "application/xml"
                | "application/javascript"
                | "application/xhtml+xml"
                | "application/rss+xml"
                | "application/atom+xml"
                | "image/svg+xml"
        )
}

/// Reads a link to a file itself. The file goes by the link given rather than the address it redirects to, which is
/// often signed and stops working within the hour (a GitHub release's), and would count as a mirror of its own.
fn try_read_direct_file(
    link: &str,
    skip_media: bool,
    direct_ctx: Option<DirectReadContext<'_>>,
    cancel: &CancelToken,
) -> Option<VideoInfo> {
    if cancel.is_cancelled() {
        return None;
    }
    let mut url = crate::browser::look::web_address(link)?;
    let client = crate::browser::look::client().ok()?;
    for hop in 0..=crate::browser::look::REDIRECTS_AT_MOST {
        if cancel.is_cancelled() {
            return None;
        }
        let response = client
            .get(url.clone())
            .timeout(Duration::from_secs(12))
            .send()
            .ok()?;
        if cancel.is_cancelled() {
            return None;
        }
        let status = response.status();
        if crate::browser::look::is_redirect(status) {
            let next = response
                .headers()
                .get(LOCATION)
                .and_then(|location| location.to_str().ok())
                .and_then(|location| url.join(location).ok())
                .filter(crate::browser::look::is_web);
            drop(response);
            let next = next.filter(|_| hop < crate::browser::look::REDIRECTS_AT_MOST)?;
            url = next;
            continue;
        }
        if status != StatusCode::OK {
            return None;
        }
        let headers = response.headers();
        let media_type = headers
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(|value| {
                value
                    .split(';')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase()
            })
            .unwrap_or_default();
        if media_type == "application/x-bittorrent" {
            return None;
        }
        if skip_media && (media_type.starts_with("video/") || media_type.starts_with("audio/")) {
            return None;
        }
        let attachment = hosts::is_attachment(headers);
        if !attachment {
            if crate::downloads::file_answer::is_page(headers) || is_web_or_text_type(&media_type) {
                return None;
            }
            crate::downloads::file_answer::strictly_the_file(status, headers, 0, None).ok()?;
        }
        let size = response.content_length().filter(|&bytes| bytes > 0)?;
        let raw_name = headers
            .get(CONTENT_DISPOSITION)
            .and_then(|value| value.to_str().ok())
            .and_then(hosts::attachment_name)
            .or_else(|| {
                let segment = url.path_segments()?.rfind(|seg| !seg.is_empty())?;
                let decoded = hosts::percent_decode(segment);
                if !attachment
                    && Path::new(&decoded)
                        .extension()
                        .is_none_or(|ext| ext.is_empty())
                {
                    return None;
                }
                Some(decoded)
            })?;
        let title = hosts::safe_name(&raw_name);
        if title.is_empty() {
            return None;
        }
        // A file host's link that only the redirect leads to a file is downloaded from there: the host can't read it.
        let address = if Host::of(link).is_some() {
            url
        } else {
            crate::browser::look::web_address(link)?
        };
        let site = address
            .host_str()
            .map(|host| host.strip_prefix("www.").unwrap_or(host))
            .filter(|host| !host.is_empty())
            .unwrap_or("direct")
            .to_owned();
        let video_id = crate::downloads::direct_video_id(address.as_str(), &title);
        let inspectable = remote_zip::accept_ranges_bytes(headers)
            && remote_zip::is_archive_candidate(&title, &media_type);
        let mut video = VideoInfo {
            site: site.clone(),
            site_name: site,
            video_id,
            url: address.to_string(),
            title,
            uploader: None,
            account: None,
            duration_seconds: None,
            upload_date: None,
            thumbnail_url: None,
            best_height: None,
            post: None,
            files: Some(FileContents {
                count: 1,
                bytes: size,
            }),
            post_files: Vec::new(),
            shared_files: Vec::new(),
            playlist: None,
            tags: Vec::new(),
            pixiv: None,
            fanbox: None,
            links: Vec::new(),
            trackers: Vec::new(),
            direct: Some(DirectDetails {
                from_browser: false,
                page: None,
                size_unknown: false,
                store_id: None,
                archive_size: Some(size),
                remote_zip_inspectable: inspectable,
                remote_zip_inspected: false,
                remote_archive_selectable: None,
            }),
            checksum: None,
        };
        drop(response);
        if inspectable
            && direct_ctx.is_some_and(|ctx| {
                rules::should_inspect_remote_zip(ctx.settings, &video, ctx.rule_id)
            })
            && remote_zip::inspect_video(&mut video, None, cancel)
                .is_err_and(|error| matches!(error, PreviewError::Cancelled))
        {
            return None;
        }
        return Some(video);
    }
    None
}

/// The address a link is read at: where a short link leads, then the mirror a mirror page names.
#[derive(Debug, PartialEq, Eq)]
struct Followed {
    /// The original normalized URL before following short links or mirror pages.
    input_url: String,
    link: String,
    /// The short link it came through, if any.
    short_link: Option<ShortLink>,
    /// All mirrors discovered when the link (or short-link target) is an aggregator page.
    aggregator: Option<mirrors::ResolvedMirrors>,
}

fn attach_origin_aliases(aliases: &mut Vec<mirrors::MirrorEntry>, followed: &Followed) {
    if let Some(resolved) = &followed.aggregator {
        mirrors::ensure_mirror(
            aliases,
            mirrors::MirrorEntry {
                url: resolved.aggregator_url.clone(),
                host_name: resolved.site_name.clone(),
                status: mirrors::MirrorStatus::Ready,
                kind: mirrors::MirrorKind::Aggregator,
                error_kind: None,
                site: None,
                video_id: None,
                checksum: None,
            },
        );
    }
    if let Some(short) = &followed.short_link {
        mirrors::ensure_mirror(
            aliases,
            mirrors::MirrorEntry {
                url: mirrors::sanitize_url_for_storage(&followed.input_url),
                host_name: short.site.to_owned(),
                status: mirrors::MirrorStatus::Ready,
                kind: mirrors::MirrorKind::ShortLink,
                error_kind: None,
                site: None,
                video_id: None,
                checksum: None,
            },
        );
    }
}

impl Followed {
    /// The error for reading the address, naming the short link it came through when nothing downloads from where
    /// it leads.
    fn explain(&self, error: PreviewError) -> PreviewError {
        match (error, &self.short_link) {
            (PreviewError::UnsupportedSite, Some(short_link)) => {
                PreviewError::ShortLinkToUnsupportedSite {
                    site: short_link.site.to_owned(),
                    target: short_link.target_site(),
                }
            }
            (error, _) => error,
        }
    }
}

/// Where `link` (from `normalize_link`) is read: a short link's target (`short_links`), then, when that or the link
/// itself is a mirror page, all of its mirrors (`mirrors::resolve_all`).
fn follow(link: &str, cancel: &CancelToken) -> Result<Followed, PreviewError> {
    let input_url = link.to_owned();
    let short_start = Instant::now();
    let short_link = short_links::resolve(link, cancel).transpose()?;
    if let Some(short_link) = &short_link {
        debug_log::write(
            Area::Web,
            format_args!(
                "Short link {} leads to {} in {}",
                mirrors::sanitize_url_for_display(link),
                mirrors::sanitize_url_for_display(&short_link.target),
                debug_log::format_elapsed(short_start.elapsed())
            ),
        );
    }
    let link = short_link
        .as_ref()
        .map_or(link, |short_link| short_link.target.as_str());
    let mirror_start = Instant::now();
    let aggregator = mirrors::resolve_all(link, cancel).transpose()?;
    let chosen = aggregator.as_ref().and_then(|resolved| {
        resolved
            .mirrors
            .iter()
            .find(|entry| {
                entry.status != mirrors::MirrorStatus::Dead
                    && mirrors::is_supported_mirror(&entry.url)
            })
            .map(|entry| entry.url.clone())
    });
    if let Some(resolved) = &aggregator {
        debug_log::write(
            Area::Web,
            format_args!(
                "Mirror page {} listed {} mirror(s) in {}",
                mirrors::sanitize_url_for_display(&resolved.aggregator_url),
                resolved.mirrors.len(),
                debug_log::format_elapsed(mirror_start.elapsed())
            ),
        );
    }
    Ok(Followed {
        input_url,
        link: chosen.unwrap_or_else(|| link.to_owned()),
        short_link,
        aggregator,
    })
}

/// Reads `link` as a file host's, or `None` when it isn't one's, or when its host leaves it to the tools: the
/// Internet Archive declines its video and audio items (`UnsupportedSite`), which yt-dlp reads with the presets.
fn read_host(
    link: &str,
    password: Option<&Password>,
    cancel: &CancelToken,
) -> Option<Result<VideoInfo, PreviewError>> {
    Host::of(link)?;
    match hosts::read_preview(link, password, cancel) {
        Err(PreviewError::UnsupportedSite) => None,
        read => Some(read),
    }
}

/// A sign-in error says which site and whether a browser is signed in to it, for the hint on the card; Instagram's
/// "rate-limit reached or login required" is a slow-down instead while a browser is signed in to it.
fn with_sign_in_state(error: PreviewError, cookies: CookieContext<'_>, link: &str) -> PreviewError {
    let lookup = cookies.as_lookup();
    match pixiv_account::explain(
        browsers::slow_down_if_signed_in_for_lookup(error, &lookup, link),
        link,
    ) {
        PreviewError::SignInRequired { detail, .. } => PreviewError::SignInRequired {
            detail,
            site: sites::sign_in_site(link).map(|site| site.name.to_owned()),
            cookies: browsers::sign_in_state_for_lookup(&lookup, link),
        },
        other => other,
    }
}

fn from_gallery(video: VideoInfo) -> Fetched {
    Fetched {
        video,
        missing_js_runtime: false,
        mirrors: Vec::new(),
    }
}

/// Tsundoku's window's read of a Patreon post (`hosts::patreon::read_for_preview`).
type PatreonRead = (Result<VideoInfo, PreviewError>, patreon::PostFacts);

/// Reads a Patreon post (`patreon`): through Tsundoku's window first (`window`), whose answer says whether the post's
/// point is a video or an audio. yt-dlp reads such a post, which then carries the links inside it (`with_links`); the
/// window's files are kept only when yt-dlp can't read it. Any other post is the window's (`one`), whose files
/// Tsundoku downloads itself, sending its links to Pending as it does. A post for paying members says so, unless it's
/// a video or an audio yt-dlp reads with the browser's sign-in, and one with nothing of its own to download sends its
/// links to Pending at once. When the window can't read the post at all, yt-dlp tries, as `read_link` lets it.
fn read_patreon<T>(
    link: &str,
    cancel: &CancelToken,
    window: impl Fn(&str, &CancelToken) -> Result<PatreonRead, PreviewError>,
    yt_dlp: impl Fn(&str, &CancelToken) -> Result<T, PreviewError>,
    one: impl Fn(VideoInfo) -> T,
    with_links: impl Fn(T, &[String]) -> T,
) -> Result<T, PreviewError> {
    let (post, facts) = match window(link, cancel) {
        Ok(read) => read,
        Err(error) => return read_after_first(error, || yt_dlp(link, cancel)),
    };
    if let Some(locked) = facts.locked {
        // The browser yt-dlp takes cookies from may be signed in to a member's account, which the window isn't.
        if facts.media
            && let Ok(found) = yt_dlp(link, cancel)
        {
            return Ok(with_links(found, &facts.links));
        }
        return Err(locked);
    }
    if facts.media {
        match yt_dlp(link, cancel) {
            Ok(found) => return Ok(with_links(found, &facts.links)),
            // The window found nothing of its own to download either: yt-dlp's reason says it best (for a video in a
            // post of the newer editor's, which yt-dlp didn't read on 2026-11-24: "No supported media found in this
            // post"). Its links go to Pending at once, as a post of text and links does.
            Err(error) if post.is_err() => {
                if matches!(post, Err(PreviewError::NoVideo { .. })) {
                    crate::post_links::send(&facts.links);
                }
                return Err(error);
            }
            Err(_) => {}
        }
    }
    match post {
        Ok(video) => Ok(one(video)),
        Err(error @ PreviewError::NoVideo { .. }) => {
            crate::post_links::send(&facts.links);
            Err(error)
        }
        Err(error) => read_after_first(error, || yt_dlp(link, cancel)),
    }
}

/// After the reader asked first (gallery-dl, or Tsundoku's window for a Patreon post) couldn't read a link: yt-dlp,
/// when the first doesn't know the link, or knows the site but failed to read it, which may be a post only yt-dlp
/// reads. Anything else, such as a missing sign-in, would fail the same way in yt-dlp: the first one's error.
fn read_after_first<T>(
    gallery_error: PreviewError,
    yt_dlp: impl FnOnce() -> Result<T, PreviewError>,
) -> Result<T, PreviewError> {
    if !matches!(
        gallery_error,
        PreviewError::UnsupportedSite
            | PreviewError::SiteError { .. }
            | PreviewError::Failed { .. }
    ) {
        return Err(gallery_error);
    }
    yt_dlp().map_err(|yt_dlp_error| match gallery_error {
        PreviewError::UnsupportedSite => yt_dlp_error,
        _ => gallery_error,
    })
}

/// Reads a link with the tool that suits it, falling back to the other when the first can't handle it, so the user
/// never has to know which one did. Image sites (`sites::prefers_images`) go to gallery-dl first, the rest to
/// yt-dlp. gallery-dl is optional: without it, a link yt-dlp finds no video at may be images, which the error says.
fn read_link<T>(
    link: &str,
    cancel: &CancelToken,
    yt_dlp: impl Fn(&str, &CancelToken) -> Result<T, PreviewError>,
    gallery_dl: impl Fn(&str, &CancelToken) -> Result<T, PreviewError>,
    has_gallery_dl: bool,
) -> Result<T, PreviewError> {
    let prefers_images = sites::prefers_images(link);
    let started = debug_log::verbose().then(Instant::now);

    if prefers_images && has_gallery_dl {
        let outcome = gallery_dl(link, cancel).or_else(|error| {
            debug_log::write_verbose(
                Area::Preview,
                format_args!("{link} gallery-dl declined; falling back to yt-dlp"),
            );
            read_after_first(error, || yt_dlp(link, cancel))
        });
        if let Some(started) = started {
            debug_log::write_verbose(
                Area::Preview,
                format_args!(
                    "{link} routed image-first -> {} in {}",
                    if outcome.is_ok() { "ok" } else { "err" },
                    debug_log::format_elapsed(started.elapsed())
                ),
            );
        }
        return outcome;
    }

    let outcome = match yt_dlp(link, cancel) {
        Err(error @ (PreviewError::UnsupportedSite | PreviewError::NoVideo { .. })) => {
            if has_gallery_dl {
                debug_log::write_verbose(
                    Area::Preview,
                    format_args!("{link} yt-dlp declined; falling back to gallery-dl"),
                );
                gallery_dl(link, cancel).map_err(|gallery_error| match gallery_error {
                    // Neither tool knows the link: yt-dlp's answer says it best.
                    PreviewError::UnsupportedSite => error,
                    other => other,
                })
            } else if prefers_images || matches!(error, PreviewError::NoVideo { .. }) {
                Err(PreviewError::ImagesNotSetUp)
            } else {
                Err(error)
            }
        }
        other => other,
    };
    if let Some(started) = started {
        debug_log::write_verbose(
            Area::Preview,
            format_args!(
                "{link} routed video-first -> {} in {}",
                if outcome.is_ok() { "ok" } else { "err" },
                debug_log::format_elapsed(started.elapsed())
            ),
        );
    }
    outcome
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn the_internet_archive_leaves_video_and_audio_to_the_tools() {
        // These are declined before anything is fetched.
        for link in [
            "https://archive.org/download/night_of_the_living_dead/night_of_the_living_dead_512kb.mp4",
            "https://web.archive.org/web/2020/https://example.com/",
            "https://www.youtube.com/watch?v=jNQXAC9IVRw",
        ] {
            assert!(
                read_host(link, None, &CancelToken::new()).is_none(),
                "{link}"
            );
        }
    }
    use crate::metadata::PostContents;

    const PHOTO: &str = "https://www.instagram.com/p/DfPQchkG1tg/";
    const VIDEO: &str = "https://www.youtube.com/watch?v=jNQXAC9IVRw";

    fn info(id: &str, post: Option<PostContents>) -> VideoInfo {
        VideoInfo {
            site: "site".to_owned(),
            site_name: "site.com".to_owned(),
            video_id: id.to_owned(),
            url: String::new(),
            title: id.to_owned(),
            uploader: None,
            account: None,
            duration_seconds: None,
            upload_date: None,
            thumbnail_url: None,
            best_height: None,
            post,
            files: None,
            post_files: Vec::new(),
            shared_files: Vec::new(),
            playlist: None,
            tags: Vec::new(),
            pixiv: None,
            fanbox: None,
            links: Vec::new(),
            trackers: Vec::new(),
            direct: None,
            checksum: None,
        }
    }

    fn images() -> PostContents {
        PostContents {
            images: 2,
            videos: 0,
            others: 0,
        }
    }

    /// Runs `read_link` with tools answering as given, and returns its answer and the tools asked, in order.
    fn read(
        link: &str,
        yt_dlp: Result<VideoInfo, PreviewError>,
        gallery_dl: Option<Result<VideoInfo, PreviewError>>,
    ) -> (Result<VideoInfo, PreviewError>, Vec<&'static str>) {
        let asked = RefCell::new(Vec::new());
        let result = read_link(
            link,
            &CancelToken::new(),
            |_, _| {
                asked.borrow_mut().push("yt-dlp");
                yt_dlp.clone()
            },
            |_, _| {
                asked.borrow_mut().push("gallery-dl");
                gallery_dl.clone().expect("gallery-dl isn't set up")
            },
            gallery_dl.is_some(),
        );
        (result, asked.into_inner())
    }

    fn no_video() -> PreviewError {
        PreviewError::NoVideo {
            detail: "No video formats found!".to_owned(),
        }
    }

    #[test]
    fn image_sites_go_to_gallery_dl_first() {
        let (result, asked) = read(
            PHOTO,
            Err(no_video()),
            Some(Ok(info("post", Some(images())))),
        );
        assert_eq!(result.unwrap().video_id, "post");
        assert_eq!(asked, ["gallery-dl"]);
    }

    #[test]
    fn other_sites_go_to_yt_dlp_first() {
        let (result, asked) = read(VIDEO, Ok(info("video", None)), Some(Ok(info("post", None))));
        assert_eq!(result.unwrap().video_id, "video");
        assert_eq!(asked, ["yt-dlp"]);
    }

    #[test]
    fn falls_back_to_gallery_dl_when_yt_dlp_finds_no_video() {
        let link = "https://unlisted-image-site.example/post/1";
        let (result, asked) = read(
            link,
            Err(no_video()),
            Some(Ok(info("post", Some(images())))),
        );
        assert_eq!(result.unwrap().video_id, "post");
        assert_eq!(asked, ["yt-dlp", "gallery-dl"]);

        let (result, _) = read(
            link,
            Err(PreviewError::UnsupportedSite),
            Some(Ok(info("post", Some(images())))),
        );
        assert_eq!(result.unwrap().video_id, "post");
    }

    #[test]
    fn falls_back_to_yt_dlp_when_gallery_dl_cant_read_the_post() {
        let site_error = PreviewError::SiteError {
            tool: ToolId::GalleryDl,
            detail: "KeyError".to_owned(),
        };
        let (result, asked) = read(PHOTO, Ok(info("reel", None)), Some(Err(site_error.clone())));
        assert_eq!(result.unwrap().video_id, "reel");
        assert_eq!(asked, ["gallery-dl", "yt-dlp"]);

        // When both fail, gallery-dl's error is the one shown, since the site is one it knows.
        let (result, _) = read(PHOTO, Err(no_video()), Some(Err(site_error.clone())));
        assert_eq!(result.unwrap_err(), site_error);
    }

    #[test]
    fn a_missing_sign_in_isnt_retried_with_the_other_tool() {
        let sign_in = PreviewError::sign_in("login page".to_owned());
        let (result, asked) = read(PHOTO, Ok(info("reel", None)), Some(Err(sign_in.clone())));
        assert_eq!(result.unwrap_err(), sign_in);
        assert_eq!(asked, ["gallery-dl"]);
    }

    #[test]
    fn an_unknown_site_says_so() {
        let (result, asked) = read(
            "https://example.com/page",
            Err(PreviewError::UnsupportedSite),
            Some(Err(PreviewError::UnsupportedSite)),
        );
        assert_eq!(result.unwrap_err(), PreviewError::UnsupportedSite);
        assert_eq!(asked, ["yt-dlp", "gallery-dl"]);
    }

    #[test]
    fn a_short_link_to_an_unknown_site_says_where_it_leads() {
        let followed = Followed {
            input_url: "https://bit.ly/example".to_owned(),
            link: "https://www.example.com/page".to_owned(),
            short_link: Some(ShortLink {
                site: "Bitly",
                target: "https://www.example.com/page".to_owned(),
            }),
            aggregator: None,
        };
        let (result, _) = read(
            &followed.link,
            Err(PreviewError::UnsupportedSite),
            Some(Err(PreviewError::UnsupportedSite)),
        );
        assert_eq!(
            followed.explain(result.unwrap_err()),
            PreviewError::ShortLinkToUnsupportedSite {
                site: "Bitly".to_owned(),
                target: "example.com".to_owned(),
            }
        );
        let unavailable = PreviewError::Unavailable {
            detail: "Video unavailable".to_owned(),
        };
        assert_eq!(
            followed.explain(unavailable.clone()),
            unavailable,
            "the target's other errors stay as they are"
        );

        let pasted = Followed {
            input_url: followed.link.clone(),
            link: followed.link.clone(),
            short_link: None,
            aggregator: None,
        };
        assert_eq!(
            pasted.explain(PreviewError::UnsupportedSite),
            PreviewError::UnsupportedSite
        );
    }

    #[test]
    fn a_link_that_is_neither_a_short_link_nor_a_mirror_page_is_read_as_it_is() {
        let link = "https://www.youtube.com/watch?v=jNQXAC9IVRw";
        assert_eq!(
            follow(link, &CancelToken::new()),
            Ok(Followed {
                input_url: link.to_owned(),
                link: link.to_owned(),
                short_link: None,
                aggregator: None,
            })
        );
    }

    const PATREON: &str = "https://www.patreon.com/posts/custom-firefox-153639294";

    /// Runs `read_patreon` with the window and yt-dlp answering as given, and returns its answer and what was asked, in
    /// order.
    fn read_post(
        window: Result<PatreonRead, PreviewError>,
        yt_dlp: Result<VideoInfo, PreviewError>,
    ) -> (Result<VideoInfo, PreviewError>, Vec<&'static str>) {
        let asked = RefCell::new(Vec::new());
        let result = read_patreon(
            PATREON,
            &CancelToken::new(),
            |_, _| {
                asked.borrow_mut().push("window");
                window.clone()
            },
            |_, _| {
                asked.borrow_mut().push("yt-dlp");
                yt_dlp.clone()
            },
            |video| video,
            |mut video, links| {
                video.links = links.to_vec();
                video
            },
        );
        (result, asked.into_inner())
    }

    fn facts(media: bool) -> patreon::PostFacts {
        patreon::PostFacts {
            media,
            locked: None,
            links: vec!["https://mega.nz/folder/abc#key".to_owned()],
        }
    }

    fn post_of_images() -> VideoInfo {
        info("images", Some(images()))
    }

    #[test]
    fn a_patreon_post_of_images_is_the_windows() {
        let (result, asked) = read_post(
            Ok((Ok(post_of_images()), facts(false))),
            Ok(info("video", None)),
        );
        let video = result.unwrap();
        assert_eq!(video.video_id, "images");
        // Its links go to Pending when its files download (`hosts::patreon::read`).
        assert!(video.links.is_empty());
        assert_eq!(asked, ["window"]);
    }

    #[test]
    fn a_patreon_posts_video_or_audio_is_yt_dlps_with_the_posts_links() {
        let (result, asked) = read_post(
            Ok((Ok(post_of_images()), facts(true))),
            Ok(info("video", None)),
        );
        let video = result.unwrap();
        assert_eq!(video.video_id, "video");
        assert_eq!(video.links, ["https://mega.nz/folder/abc#key"]);
        assert_eq!(asked, ["window", "yt-dlp"]);

        // When yt-dlp can't read it, the window's files are downloaded instead, if it found any.
        let refused = PreviewError::Failed {
            detail: "HTTP Error 403".to_owned(),
        };
        let (result, _) = read_post(
            Ok((Ok(post_of_images()), facts(true))),
            Err(refused.clone()),
        );
        assert_eq!(result.unwrap().video_id, "images");
        let (result, _) = read_post(
            Ok((Err(patreon::nothing_of_its_own(0)), facts(true))),
            Err(refused.clone()),
        );
        assert_eq!(result.unwrap_err(), refused);
    }

    #[test]
    fn a_patreon_post_for_members_says_so() {
        let locked = PreviewError::PatreonLocked {
            cents: 500,
            currency: Some("USD".to_owned()),
        };
        let locked_read = |media: bool| -> Result<PatreonRead, PreviewError> {
            Ok((
                Err(locked.clone()),
                patreon::PostFacts {
                    locked: Some(locked.clone()),
                    ..facts(media)
                },
            ))
        };
        let (result, asked) = read_post(locked_read(false), Ok(info("video", None)));
        assert_eq!(result.unwrap_err(), locked);
        assert_eq!(asked, ["window"]);

        // A members' video or audio may open with the browser's sign-in, which yt-dlp reads with.
        let (result, asked) = read_post(locked_read(true), Ok(info("video", None)));
        assert_eq!(result.unwrap().video_id, "video");
        assert_eq!(asked, ["window", "yt-dlp"]);
        let (result, _) = read_post(locked_read(true), Err(no_video()));
        assert_eq!(result.unwrap_err(), locked);
    }

    #[test]
    fn a_patreon_post_of_text_and_links_has_nothing_of_its_own() {
        let (result, asked) = read_post(
            Ok((Err(patreon::nothing_of_its_own(1)), facts(false))),
            Ok(info("video", None)),
        );
        assert_eq!(result.unwrap_err(), patreon::nothing_of_its_own(1));
        assert_eq!(asked, ["window"]);
    }

    #[test]
    fn a_patreon_post_the_window_cant_read_goes_to_yt_dlp() {
        let failed = PreviewError::Failed {
            detail: "Patreon answered 403".to_owned(),
        };
        let (result, asked) = read_post(Err(failed.clone()), Ok(info("video", None)));
        assert_eq!(result.unwrap().video_id, "video");
        assert_eq!(asked, ["window", "yt-dlp"]);
        let (result, _) = read_post(Err(failed.clone()), Err(no_video()));
        assert_eq!(result.unwrap_err(), failed);
    }

    #[test]
    fn without_gallery_dl_a_photo_asks_for_it() {
        let (result, asked) = read(PHOTO, Err(no_video()), None);
        assert_eq!(result.unwrap_err(), PreviewError::ImagesNotSetUp);
        assert_eq!(asked, ["yt-dlp"]);

        // A reel still works with yt-dlp alone.
        let (result, _) = read(PHOTO, Ok(info("reel", None)), None);
        assert_eq!(result.unwrap().video_id, "reel");

        // Elsewhere, an unknown site stays an unknown site.
        let (result, _) = read(
            "https://example.com/page",
            Err(PreviewError::UnsupportedSite),
            None,
        );
        assert_eq!(result.unwrap_err(), PreviewError::UnsupportedSite);
    }

    #[test]
    fn a_redirected_direct_link_is_one_mirror_under_its_own_address() {
        use crate::hosts::test_server::{Reply, TestServer};

        let storage = TestServer::start(|_| {
            Reply::new(200, vec![7u8; 4096])
                .with("Content-Type", "application/octet-stream")
                .with("Content-Disposition", "attachment; filename=setup.exe")
        });
        let signed = storage.url("/asset/1f0c?sp=r&se=soon&jwt=temporary");
        let site = TestServer::start(move |_| {
            Reply::new(302, Vec::new()).with("Location", signed.clone())
        });
        // The storage is on another host than the site, as a GitHub release's is.
        let link = site
            .url("/releases/download/1.0/setup.exe")
            .replace("127.0.0.1", "localhost");

        let video = try_read_direct_file(&link, false, None, &CancelToken::new())
            .expect("the file behind the redirect is read");
        assert_eq!(video.url, link);
        assert_eq!(video.site, "localhost");
        assert_eq!(video.site_name, "localhost");
        assert_eq!(video.title, "setup.exe");
        assert_eq!(video.files.map(|files| files.bytes), Some(4096));

        // Pending keeps the link as pasted while another one folds into it, then the file once it's read.
        let mut known = Vec::new();
        mirrors::set_mirror_status(&mut known, &link, mirrors::MirrorStatus::Untried, None);
        mirrors::ensure_mirror(
            &mut known,
            mirrors::mirror_from_video(&video, mirrors::MirrorStatus::Ready),
        );
        assert_eq!(known.len(), 1);
        assert_eq!(known[0].url, link);
        assert_eq!(known[0].status, mirrors::MirrorStatus::Ready);
    }

    #[test]
    fn reads_direct_http_files_and_rejects_pages_torrents_and_errors() {
        use crate::hosts::test_server::{Reply, TestServer};

        let server = TestServer::start(|request| match request.path.as_str() {
            "/files/mod-pack.zip" => {
                Reply::new(200, vec![9u8; 4096]).with("Content-Type", "application/zip")
            }
            "/dl/42" => Reply::new(200, vec![5u8; 2048])
                .with("Content-Type", "application/octet-stream")
                .with(
                    "Content-Disposition",
                    "attachment; filename=\"installer.exe\"",
                ),
            "/redirect-me" => Reply::new(302, Vec::new()).with("Location", "/files/mod-pack.zip"),
            "/page.html" => Reply::new(200, b"<html>hi</html>".to_vec())
                .with("Content-Type", "text/html; charset=utf-8"),
            "/sample.torrent" => Reply::new(200, b"d8:announce1:a".to_vec())
                .with("Content-Type", "application/x-bittorrent"),
            "/video.mp4" => Reply::new(200, vec![9u8; 2048]).with("Content-Type", "video/mp4"),
            _ => Reply::new(404, b"missing".to_vec()).with("Content-Type", "text/plain"),
        });

        let cancel = CancelToken::new();
        let zip = try_read_direct_file(&server.url("/files/mod-pack.zip"), false, None, &cancel)
            .expect("direct zip succeeds");
        assert_eq!(zip.title, "mod-pack.zip");
        assert_eq!(zip.files.as_ref().map(|f| f.bytes), Some(4096));
        assert_eq!(
            zip.direct,
            Some(DirectDetails {
                from_browser: false,
                page: None,
                size_unknown: false,
                store_id: None,
                archive_size: Some(4096),
                remote_zip_inspectable: false,
                remote_zip_inspected: false,
                remote_archive_selectable: None,
            })
        );

        let attached = try_read_direct_file(&server.url("/dl/42"), false, None, &cancel)
            .expect("attachment succeeds");
        assert_eq!(attached.title, "installer.exe");
        assert_eq!(attached.files.as_ref().map(|f| f.bytes), Some(2048));

        let redirected = try_read_direct_file(&server.url("/redirect-me"), false, None, &cancel)
            .expect("redirect to zip succeeds");
        assert_eq!(redirected.url, server.url("/redirect-me"));
        assert_eq!(redirected.title, "mod-pack.zip");

        assert!(try_read_direct_file(&server.url("/page.html"), false, None, &cancel).is_none());
        assert!(
            try_read_direct_file(&server.url("/sample.torrent"), false, None, &cancel).is_none()
        );
        assert!(try_read_direct_file(&server.url("/missing.zip"), false, None, &cancel).is_none());
        assert!(try_read_direct_file(&server.url("/video.mp4"), true, None, &cancel).is_none());
        assert!(
            try_read_direct_file(&server.url("/files/mod-pack.zip"), true, None, &cancel).is_some()
        );

        assert_eq!(
            direct_probe_mode(&VideoInfo {
                site: "directlink".to_owned(),
                ..zip.clone()
            }),
            Some(false)
        );
        assert_eq!(
            direct_probe_mode(&VideoInfo {
                site: "Directlink".to_owned(),
                ..zip.clone()
            }),
            Some(false)
        );
        assert_eq!(
            direct_probe_mode(&VideoInfo {
                site: "generic".to_owned(),
                best_height: None,
                duration_seconds: None,
                ..zip.clone()
            }),
            Some(true)
        );
        assert_eq!(
            direct_probe_mode(&VideoInfo {
                site: "generic".to_owned(),
                best_height: Some(1080),
                duration_seconds: None,
                ..zip.clone()
            }),
            None
        );
        assert_eq!(
            direct_probe_mode(&VideoInfo {
                site: "youtube".to_owned(),
                ..zip
            }),
            None
        );
    }

    #[test]
    fn aggregator_fallback_skips_dead_steps_past_host_failure_and_keeps_statuses() {
        let dead_url = "https://gofile.io/d/dead1".to_owned();
        let failed_url = "https://www.mediafire.com/file/mf1/ModPack_v2.zip/file".to_owned();
        let ok_url = "https://mega.nz/file/ok1#key".to_owned();
        let agg_url = "https://multiup.io/en/mirror/xyz".to_owned();
        let resolved = mirrors::ResolvedMirrors {
            site_name: "MultiUp".to_owned(),
            aggregator_url: agg_url.clone(),
            mirrors: vec![
                mirrors::MirrorEntry {
                    url: dead_url.clone(),
                    host_name: "Gofile".to_owned(),
                    status: mirrors::MirrorStatus::Dead,
                    kind: mirrors::MirrorKind::Mirror,
                    error_kind: None,
                    site: None,
                    video_id: None,
                    checksum: None,
                },
                mirrors::MirrorEntry {
                    url: failed_url.clone(),
                    host_name: "MediaFire".to_owned(),
                    status: mirrors::MirrorStatus::Untried,
                    kind: mirrors::MirrorKind::Mirror,
                    error_kind: None,
                    site: None,
                    video_id: None,
                    checksum: None,
                },
                mirrors::MirrorEntry {
                    url: ok_url.clone(),
                    host_name: "MEGA".to_owned(),
                    status: mirrors::MirrorStatus::Untried,
                    kind: mirrors::MirrorKind::Mirror,
                    error_kind: None,
                    site: None,
                    video_id: None,
                    checksum: None,
                },
            ],
        };
        let followed = Followed {
            input_url: agg_url.clone(),
            link: ok_url.clone(),
            short_link: None,
            aggregator: Some(resolved.clone()),
        };
        let asked = RefCell::new(Vec::new());
        let (result, all_mirrors) = read_aggregator_with(
            &followed,
            &resolved,
            &CancelToken::new(),
            |candidate| {
                asked.borrow_mut().push(candidate.to_owned());
                if candidate == failed_url {
                    Err(PreviewError::Unavailable {
                        detail: "removed".to_owned(),
                    })
                } else {
                    Ok(Fetched {
                        video: VideoInfo {
                            site: "mega".to_owned(),
                            site_name: "mega.nz".to_owned(),
                            video_id: "ok1".to_owned(),
                            url: ok_url.clone(),
                            title: "ModPack_v2.zip".to_owned(),
                            uploader: None,
                            account: None,
                            duration_seconds: None,
                            upload_date: None,
                            thumbnail_url: None,
                            best_height: None,
                            post: None,
                            files: Some(FileContents {
                                count: 1,
                                bytes: 4096,
                            }),
                            post_files: Vec::new(),
                            shared_files: Vec::new(),
                            playlist: None,
                            tags: Vec::new(),
                            pixiv: None,
                            fanbox: None,
                            links: Vec::new(),
                            trackers: Vec::new(),
                            direct: None,
                            checksum: None,
                        },
                        missing_js_runtime: false,
                        mirrors: Vec::new(),
                    })
                }
            },
            |error, _| error,
        );
        let fetched = result.expect("fallback succeeds on second alive mirror");
        assert_eq!(fetched.video.url, ok_url);
        assert_eq!(*asked.borrow(), [failed_url.clone(), ok_url.clone()]);
        let status_of = |url: &str| {
            all_mirrors
                .iter()
                .find(|entry| entry.url == url)
                .map(|entry| entry.status)
        };
        assert_eq!(status_of(&dead_url), Some(mirrors::MirrorStatus::Dead));
        assert_eq!(status_of(&failed_url), Some(mirrors::MirrorStatus::Dead));
        assert_eq!(status_of(&ok_url), Some(mirrors::MirrorStatus::Ready));
        assert!(
            all_mirrors
                .iter()
                .any(|entry| entry.kind == mirrors::MirrorKind::Aggregator && entry.url == agg_url),
            "aggregator URL must remain saved as alias: {all_mirrors:?}"
        );
    }

    #[test]
    fn direct_zip_marks_inspectable_and_auto_peeks_only_when_opted_in() {
        use std::io::{Cursor, Write};
        use zip::ZipWriter;
        use zip::write::SimpleFileOptions;

        use crate::hosts::test_server::{Reply, TestServer};

        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            zip.start_file("dir/file.txt", SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"zipped").unwrap();
            zip.finish().unwrap();
        }
        let archive = cursor.into_inner();
        let server = TestServer::start(move |request| {
            if let Some(range) = request.header("range") {
                let span = range.strip_prefix("bytes=").unwrap();
                let (s, e) = span.split_once('-').unwrap();
                let start = s.parse::<usize>().unwrap();
                let end = e
                    .parse::<usize>()
                    .unwrap_or(archive.len() - 1)
                    .min(archive.len() - 1);
                return Reply::new(206, archive[start..=end].to_vec())
                    .with("Content-Type", "application/zip")
                    .with("Accept-Ranges", "bytes")
                    .with(
                        "Content-Range",
                        format!("bytes {start}-{end}/{}", archive.len()),
                    );
            }
            Reply::new(200, archive.clone())
                .with("Content-Type", "application/zip")
                .with("Accept-Ranges", "bytes")
        });

        let cancel = CancelToken::new();
        let mut settings = Settings::default();
        let off = try_read_direct_file(
            &server.url("/pack.zip"),
            false,
            Some(DirectReadContext {
                settings: &settings,
                rule_id: None,
            }),
            &cancel,
        )
        .unwrap();
        assert!(off.direct.as_ref().unwrap().remote_zip_inspectable);
        assert!(!off.direct.as_ref().unwrap().remote_zip_inspected);
        assert!(off.shared_files.is_empty());

        settings.downloads.unpack.inspect_remote_zip = true;
        let on = try_read_direct_file(
            &server.url("/pack.zip"),
            false,
            Some(DirectReadContext {
                settings: &settings,
                rule_id: None,
            }),
            &cancel,
        )
        .unwrap();
        assert!(on.direct.as_ref().unwrap().remote_zip_inspected);
        assert_eq!(on.shared_files.len(), 1);
        assert_eq!(on.shared_files[0].path, "dir/file.txt");
    }

    #[test]
    fn direct_7z_and_rar_mark_inspectable_and_reject_multipart_names() {
        use crate::hosts::test_server::{Reply, TestServer};

        let sevenz = crate::remote_zip::sevenz::tests::build_non_solid_7z(&[("a/file.txt", b"7z")]);
        let rar = crate::remote_zip::rar::tests::build_rar5_store(&[("r/item.txt", b"rar")], false);
        let server = TestServer::start(move |request| {
            let body = if request.path.ends_with(".7z") {
                sevenz.clone()
            } else {
                rar.clone()
            };
            let content_type = if request.path.ends_with(".7z") {
                "application/x-7z-compressed"
            } else {
                "application/vnd.rar"
            };
            if let Some(range) = request.header("range") {
                let span = range.strip_prefix("bytes=").unwrap();
                let (s, e) = span.split_once('-').unwrap();
                let start = s.parse::<usize>().unwrap();
                let end = e
                    .parse::<usize>()
                    .unwrap_or(body.len() - 1)
                    .min(body.len() - 1);
                return Reply::new(206, body[start..=end].to_vec())
                    .with("Content-Type", content_type)
                    .with("Accept-Ranges", "bytes")
                    .with(
                        "Content-Range",
                        format!("bytes {start}-{end}/{}", body.len()),
                    );
            }
            Reply::new(200, body)
                .with("Content-Type", content_type)
                .with("Accept-Ranges", "bytes")
        });

        let cancel = CancelToken::new();
        let mut settings = Settings::default();
        let rar_off = try_read_direct_file(
            &server.url("/pack.rar"),
            false,
            Some(DirectReadContext {
                settings: &settings,
                rule_id: None,
            }),
            &cancel,
        )
        .unwrap();
        assert!(rar_off.direct.as_ref().unwrap().remote_zip_inspectable);
        assert!(!rar_off.direct.as_ref().unwrap().remote_zip_inspected);

        let multipart = try_read_direct_file(
            &server.url("/pack.part1.rar"),
            false,
            Some(DirectReadContext {
                settings: &settings,
                rule_id: None,
            }),
            &cancel,
        )
        .unwrap();
        assert!(!multipart.direct.as_ref().unwrap().remote_zip_inspectable);

        settings.downloads.unpack.inspect_remote_zip = true;
        let sevenz_on = try_read_direct_file(
            &server.url("/pack.7z"),
            false,
            Some(DirectReadContext {
                settings: &settings,
                rule_id: None,
            }),
            &cancel,
        )
        .unwrap();
        assert!(sevenz_on.direct.as_ref().unwrap().remote_zip_inspected);
        assert_eq!(
            sevenz_on.direct.as_ref().unwrap().remote_archive_selectable,
            Some(true)
        );
        assert_eq!(sevenz_on.shared_files.len(), 1);
        assert_eq!(sevenz_on.shared_files[0].path, "a/file.txt");
    }
}
