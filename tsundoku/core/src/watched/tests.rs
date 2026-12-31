//! The watched sources, checked by a fake reader the tests answer for, queueing into a queue whose downloads fail at
//! once, so what was added stays in it to look at.

use std::sync::Condvar;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use super::*;
use crate::data_folder::DataPaths;
use crate::downloads::{
    DownloadProgress, JobOutcome, JobRunner, JobSpec, QueueItem, QueueListener, QueueServices,
};
use crate::history::NewDownload;
use crate::listing::ListedItem;
use crate::rules::DownloadKind;
use crate::settings::UnpackPlace;
use crate::test_wait::wait_until;
use crate::tools::ToolManager;

/// Answers each check with the listing a test set, newest first, noting whether the check said the items reached what
/// it had seen (`reached`), which links it started reading (`started`), and holding a read of a link a test holds until
/// it's released.
#[derive(Default)]
struct FakeReader {
    listing: Mutex<Vec<String>>,
    failure: Mutex<Option<PreviewError>>,
    reads: AtomicUsize,
    reached: Mutex<Option<bool>>,
    started: Mutex<Vec<String>>,
    held: Mutex<HashSet<String>>,
    released: Condvar,
    /// Whether the listing gives each item a picture (`picture_of`).
    pictures: AtomicBool,
    /// What the read met past its items (`Listing::also_read`).
    also_read: Mutex<Vec<String>>,
    /// Items returned as locked Fanbox posts (keyed by ID -> fee).
    locked: Mutex<HashMap<String, u32>>,
    /// Progress updates to emit during each check.
    progress: Mutex<Vec<ListingProgress>>,
    /// Per-URL listing override when testing multiple sources in parallel.
    by_url: Mutex<HashMap<String, Vec<String>>>,
    /// Optional resolved cookie attribution to stamp onto returned listings.
    resolved_cookies: Mutex<Option<crate::browsers::CookieAttribution>>,
}

impl FakeReader {
    fn lists(&self, ids: &[&str]) {
        *lock(&self.listing) = ids.iter().map(|id| (*id).to_owned()).collect();
    }

    fn lists_for(&self, url: &str, ids: &[&str]) {
        lock(&self.by_url).insert(
            url.to_owned(),
            ids.iter().map(|id| (*id).to_owned()).collect(),
        );
    }

    fn set_locked(&self, entries: &[(&str, u32)]) {
        *lock(&self.locked) = entries
            .iter()
            .map(|(id, fee)| ((*id).to_owned(), *fee))
            .collect();
    }

    /// The links whose reads started, in that order.
    fn started(&self) -> Vec<String> {
        lock(&self.started).clone()
    }

    /// Reads of `url` wait until it's released.
    fn hold(&self, url: &str) {
        lock(&self.held).insert(url.to_owned());
    }

    fn release(&self, url: &str) {
        lock(&self.held).remove(url);
        self.released.notify_all();
    }
}

impl ListingReader for FakeReader {
    fn read(
        &self,
        url: &str,
        cookie_source: Option<&CookieSource>,
        _cancel: &CancelToken,
        reached: &dyn Fn(&Listing) -> bool,
    ) -> Result<Listing, PreviewError> {
        self.read_with_progress(url, cookie_source, _cancel, reached, &|_| {})
    }

    fn read_with_progress(
        &self,
        url: &str,
        _cookie_source: Option<&CookieSource>,
        _cancel: &CancelToken,
        reached: &dyn Fn(&Listing) -> bool,
        on_progress: &(dyn Fn(ListingProgress) + Sync),
    ) -> Result<Listing, PreviewError> {
        lock(&self.started).push(url.to_owned());
        for progress in lock(&self.progress).clone() {
            on_progress(progress);
        }
        // A test that never releases fails on its own wait rather than hanging here.
        drop(
            self.released
                .wait_timeout_while(lock(&self.held), Duration::from_secs(10), |held| {
                    held.contains(url)
                })
                .unwrap(),
        );
        self.reads.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = lock(&self.failure).clone() {
            return Err(error);
        }
        let read = |id: &String| {
            let locked = lock(&self.locked).get(id).copied();
            VideoInfo {
                thumbnail_url: self.pictures.load(Ordering::SeqCst).then(|| picture_of(id)),
                fanbox: locked.map(|fee| crate::metadata::FanboxDetails { fee, locked: true }),
                ..video(id)
            }
        };
        let listing = Listing {
            kind: ListingKind::Channel,
            title: "Renamed Channel".to_owned(),
            uploader: None,
            site_name: "youtube.com".to_owned(),
            url: url.to_owned(),
            thumbnail_url: None,
            total: None,
            media_total: None,
            pace: None,
            newest_only: true,
            items: lock(&self.by_url)
                .get(url)
                .cloned()
                .unwrap_or_else(|| lock(&self.listing).clone())
                .iter()
                .map(|id| ListedItem {
                    video: read(id),
                    approximate_date: None,
                    last_download: None,
                    in_queue: false,
                })
                .collect(),
            more: None,
            also_read: lock(&self.also_read).iter().map(read).collect(),
            resolved_cookies: lock(&self.resolved_cookies).clone(),
        };
        *lock(&self.reached) = Some(reached(&listing));
        Ok(listing)
    }
}

/// Fails each run at once, noting where it would have unpacked its archives (`None` for left packed).
#[derive(Default)]
struct FailingRunner {
    unpacked_to: Mutex<Vec<Option<UnpackPlace>>>,
}

impl FailingRunner {
    fn unpacked_to(&self) -> Vec<Option<UnpackPlace>> {
        lock(&self.unpacked_to).clone()
    }
}

impl JobRunner for FailingRunner {
    fn run(
        &self,
        job: &JobSpec,
        _cancel: &CancelToken,
        _on_progress: &mut dyn FnMut(DownloadProgress),
    ) -> JobOutcome {
        lock(&self.unpacked_to).push(job.unpack.as_ref().map(|unpack| unpack.place));
        JobOutcome::Failed(DownloadError::NoFile)
    }
}

struct NoQueueEvents;

impl QueueListener for NoQueueEvents {
    fn changed(&self, _items: &[QueueItem]) {}
    fn progress(&self, _id: i64, _progress: &DownloadProgress) {}
}

#[derive(Default)]
struct CountingListener {
    changes: AtomicUsize,
    scheduled_changes: AtomicUsize,
    followed_changes: AtomicUsize,
    progress_events: Mutex<Vec<WatchedProgressEvent>>,
    scheduled_summaries: Mutex<Vec<ScheduledCheckSummary>>,
}

impl WatchedListener for CountingListener {
    fn changed(&self, _sources: &[WatchedSource]) {
        self.changes.fetch_add(1, Ordering::SeqCst);
    }

    fn changed_scheduled(&self, _sources: &[WatchedSource]) {
        self.scheduled_changes.fetch_add(1, Ordering::SeqCst);
    }

    fn followed_changed(&self) {
        self.followed_changes.fetch_add(1, Ordering::SeqCst);
    }

    fn progress(&self, event: &WatchedProgressEvent) {
        lock(&self.progress_events).push(event.clone());
    }

    fn scheduled_found(&self, summary: ScheduledCheckSummary) {
        lock(&self.scheduled_summaries).push(summary);
    }
}

struct Test {
    folder: tempfile::TempDir,
    database: Arc<Database>,
    history: Arc<History>,
    queue: Arc<DownloadQueue>,
    settings: Arc<SettingsStore>,
    runner: Arc<FailingRunner>,
    reader: Arc<FakeReader>,
    listener: Arc<CountingListener>,
    sources: Arc<WatchedSources>,
}

const CHANNEL: &str = "https://www.youtube.com/@someone/videos";

impl Test {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let database = Arc::new(Database::open_in_memory().unwrap());
        let history = Arc::new(
            History::new(Arc::clone(&database), folder.path().join("archive.txt")).unwrap(),
        );
        let settings = Arc::new(SettingsStore::open(folder.path().join("settings.json")).unwrap());
        let downloads = folder.path().join("downloads").display().to_string();
        settings
            .update(|settings| {
                settings.downloads.cookies_browser = None;
                settings.downloads.folder = Some(downloads.clone());
                // Nothing runs, so queued items stay waiting to be looked at.
                settings.downloads.at_once = 1;
            })
            .unwrap();
        let presets = Arc::new(PresetManager::new(Arc::clone(&settings)));
        let runner = Arc::new(FailingRunner::default());
        let queue = DownloadQueue::open(QueueServices {
            database: Arc::clone(&database),
            history: Arc::clone(&history),
            tools: Arc::new(ToolManager::new(
                DataPaths::new(folder.path().to_path_buf()),
                Arc::clone(&settings),
                "0.0.0".to_owned(),
            )),
            presets: Arc::clone(&presets),
            settings: Arc::clone(&settings),
            logs_folder: folder.path().join("logs"),
            runner: runner.clone() as Arc<dyn JobRunner>,
            listener: Arc::new(NoQueueEvents),
            source_choices: Arc::new(WatchedChoices::new(Arc::clone(&database))),
        })
        .unwrap();
        let reader = Arc::new(FakeReader::default());
        let listener = Arc::new(CountingListener::default());
        let sources = WatchedSources::open(WatchedServices {
            database: Arc::clone(&database),
            history: Arc::clone(&history),
            queue: Arc::clone(&queue),
            presets,
            settings: Arc::clone(&settings),
            reader: reader.clone() as Arc<dyn ListingReader>,
            listener: listener.clone() as Arc<dyn WatchedListener>,
            pictures_folder: folder.path().join("pictures"),
        });
        Self {
            folder,
            database,
            history,
            queue,
            settings,
            runner,
            reader,
            listener,
            sources,
        }
    }

    /// Adds the channel as the picker listed it, with these items newest first.
    fn add(&self, ids: &[&str], first: FirstItems) -> i64 {
        self.add_at(CHANNEL, ids, first)
    }

    /// Adds the listing at `url` as the picker listed it, with these items newest first.
    fn add_at(&self, url: &str, ids: &[&str], first: FirstItems) -> i64 {
        self.sources
            .add(NewWatchedSource {
                url: url.to_owned(),
                kind: ListingKind::Channel,
                name: "Someone".to_owned(),
                custom_name: None,
                site_name: "youtube.com".to_owned(),
                thumbnail_url: None,
                items: ids
                    .iter()
                    .map(|id| ListedVideo {
                        video: video(id),
                        approximate_date: None,
                    })
                    .collect(),
                first,
                folder: None,
                preset_id: None,
                cookie_source: None,
                resolved_cookies: None,
            })
            .unwrap()
    }

    /// Adds the channel with these items newest first, all of them new, as checks would have found them.
    fn add_new(&self, ids: &[&str]) -> i64 {
        self.add_new_at(CHANNEL, ids)
    }

    /// Adds the listing at `url` with these items newest first, all of them new, as checks would have found them.
    fn add_new_at(&self, url: &str, ids: &[&str]) -> i64 {
        let id = self.add_at(url, ids, FirstItems::FromNow);
        let keys: Vec<ItemKey> = ids.iter().map(|id| key(id)).collect();
        self.sources
            .store
            .set_state(id, &keys, ItemState::New)
            .unwrap();
        id
    }

    fn queued_ids(&self) -> Vec<String> {
        self.queue
            .items()
            .into_iter()
            .map(|item| item.video.video_id)
            .collect()
    }

    fn source(&self, id: i64) -> WatchedSource {
        self.sources
            .list()
            .unwrap()
            .into_iter()
            .find(|source| source.id == id)
            .unwrap()
    }

    fn new_ids(&self, id: i64) -> Vec<String> {
        ids(&self.source(id).new_items)
    }

    fn locked_ids(&self, id: i64) -> Vec<String> {
        ids(&self.source(id).locked_items)
    }

    fn skipped_ids(&self, id: i64) -> Vec<String> {
        ids(&self.source(id).skipped_items)
    }

    fn check(&self, id: i64) {
        let reads = self.reader.reads.load(Ordering::SeqCst);
        self.sources.check(id).unwrap();
        wait_until("the check ends", || {
            self.reader.reads.load(Ordering::SeqCst) > reads && !self.source(id).checking
        });
    }

    fn downloaded(&self, id: &str) {
        self.history
            .record(
                &video(id),
                &NewDownload {
                    preset: "Best Video".to_owned(),
                    file_path: self
                        .folder
                        .path()
                        .join(format!("{id}.mkv"))
                        .display()
                        .to_string(),
                    files: Vec::new(),
                    file_size: None,
                    format: None,
                    downloaded_at: 1,
                    origin: Default::default(),
                    kind: DownloadKind::Video,
                    share_paths: Vec::new(),
                    rule_details: Default::default(),
                },
            )
            .unwrap();
    }
}

fn video(id: &str) -> VideoInfo {
    VideoInfo {
        site: "youtube".to_owned(),
        site_name: "youtube.com".to_owned(),
        video_id: id.to_owned(),
        url: format!("https://www.youtube.com/watch?v={id}"),
        title: format!("Title of {id}"),
        uploader: Some("Someone".to_owned()),
        account: None,
        duration_seconds: Some(10.0),
        upload_date: None,
        thumbnail_url: None,
        best_height: Some(1080),
        post: None,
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

fn picture_of(id: &str) -> String {
    format!("https://pictures.example/{id}.jpg")
}

fn key(id: &str) -> ItemKey {
    ItemKey::of(&video(id))
}

fn ids(items: &[WatchedItem]) -> Vec<String> {
    items
        .iter()
        .map(|item| item.video.video_id.clone())
        .collect()
}

#[test]
fn adding_downloads_what_was_asked_and_knows_the_rest() {
    // Nothing now: a check lists only what came after.
    let test = Test::new();
    let id = test.add(&["a", "b", "c"], FirstItems::FromNow);
    assert!(test.queued_ids().is_empty());
    assert!(test.new_ids(id).is_empty());
    test.reader.lists(&["n", "a", "b", "c"]);
    test.check(id);
    assert_eq!(test.new_ids(id), ["n"]);

    // The latest two listed, but the downloaded one.
    let test = Test::new();
    test.downloaded("b");
    let id = test.add(&["a", "b", "c", "d", "e"], FirstItems::Latest { count: 2 });
    assert_eq!(
        test.queued_ids(),
        ["a"],
        "the downloaded one isn't downloaded again"
    );
    assert!(test.new_ids(id).is_empty());
    test.reader.lists(&["a", "b", "c", "d", "e"]);
    test.check(id);
    assert!(
        test.new_ids(id).is_empty(),
        "what it didn't download is known"
    );

    // Everything listed, but what the history has, each once.
    let test = Test::new();
    test.downloaded("b");
    let id = test.add(&["a", "b", "c", "a"], FirstItems::All);
    assert_eq!(test.queued_ids(), ["a", "c"]);
    let source = test.source(id);
    assert!(source.new_items.is_empty() && source.skipped_items.is_empty());
    assert_eq!(
        test.queue.items()[0]
            .source
            .as_ref()
            .map(|source| source.url.as_str()),
        Some(CHANNEL),
        "the Downloads view shows them under their source"
    );
    assert!(matches!(
        test.sources.add(NewWatchedSource {
            url: CHANNEL.to_owned(),
            kind: ListingKind::Channel,
            name: String::new(),
            custom_name: None,
            site_name: String::new(),
            thumbnail_url: None,
            items: Vec::new(),
            first: FirstItems::All,
            folder: None,
            preset_id: None,
            cookie_source: None,
            resolved_cookies: None,
        }),
        Err(WatchedError::AlreadyWatched)
    ));
    assert_eq!(
        test.queued_ids().len(),
        2,
        "nothing queued for a refused one"
    );
}

#[test]
fn adding_downloads_the_items_ticked_with_the_sources_choices() {
    let test = Test::new();
    test.downloaded("b");
    test.queue
        .add_many(
            vec![QueuePick {
                video: video("d"),
                preset_id: Some(crate::presets::DEFAULT_PRESET_ID.to_owned()),
                overwrite: false,
                folder: None,
                quality: None,
                clip_range: None,
                exact_cut: false,
            }],
            None,
        )
        .unwrap();
    let id = test
        .sources
        .add(NewWatchedSource {
            url: CHANNEL.to_owned(),
            kind: ListingKind::Channel,
            name: "Someone".to_owned(),
            custom_name: None,
            site_name: "youtube.com".to_owned(),
            thumbnail_url: None,
            items: ["a", "b", "c", "d"]
                .iter()
                .map(|id| ListedVideo {
                    video: video(id),
                    approximate_date: None,
                })
                .collect(),
            // "x" isn't listed, and "d" is in the queue already.
            first: FirstItems::Picked {
                items: vec![key("b"), key("c"), key("d"), key("x")],
            },
            folder: Some("Channels\\{uploader}".to_owned()),
            preset_id: None,
            cookie_source: None,
            resolved_cookies: None,
        })
        .unwrap();
    let queued: Vec<(String, bool, bool)> = test
        .queue
        .items()
        .into_iter()
        .map(|item| (item.video.video_id, item.overwrite, item.folder_chosen))
        .collect();
    assert_eq!(
        queued,
        [
            ("d".to_owned(), false, false),
            ("b".to_owned(), true, true),
            ("c".to_owned(), false, true),
        ],
        "the downloaded one again with the preset it had, replacing its file, both in the source's folder"
    );
    assert!(
        test.queue.items()[1]
            .folder
            .ends_with(&format!("Channels{}Someone", std::path::MAIN_SEPARATOR))
    );
    let source = test.source(id);
    assert!(source.new_items.is_empty() && source.skipped_items.is_empty());
    test.reader.lists(&["a", "b", "c", "d"]);
    test.check(id);
    assert!(
        test.new_ids(id).is_empty(),
        "the one left unticked is known"
    );
}

#[test]
fn a_check_keeps_only_what_it_doesnt_know() {
    let test = Test::new();
    let id = test.add(&["x", "c", "d", "e", "f"], FirstItems::FromNow);
    test.downloaded("b");
    // "x" is pinned above the newest: the check goes on past it, and past "b", downloaded, to three known in a row.
    test.reader
        .lists(&["x", "a", "b", "c", "d", "e", "f", "old"]);
    test.check(id);
    let source = test.source(id);
    assert_eq!(ids(&source.new_items), ["a"]);
    assert_eq!(source.name, "Renamed Channel");
    assert!(source.last_error.is_none());

    test.reader.lists(&["n", "x", "a", "b", "c", "d"]);
    test.check(id);
    assert_eq!(
        test.new_ids(id),
        ["n", "a"],
        "the latest find first, each found once"
    );
}

#[test]
fn a_check_gives_the_items_it_has_the_pictures_it_reads_for_them() {
    let test = Test::new();
    // Listed without pictures, as an X account's videos were before their covers were read.
    let id = test.add_new(&["b", "c", "d"]);
    let pictures = |test: &Test| -> Vec<(String, Option<String>)> {
        test.source(id)
            .new_items
            .iter()
            .map(|item| {
                (
                    item.video.video_id.clone(),
                    item.video.thumbnail_url.clone(),
                )
            })
            .collect()
    };
    assert!(pictures(&test).iter().all(|(_, picture)| picture.is_none()));

    test.sources.skip(id, &[key("d")]).unwrap();
    test.reader.pictures.store(true, Ordering::SeqCst);
    test.reader.lists(&["a", "b", "c", "d"]);
    test.check(id);
    assert_eq!(
        pictures(&test),
        [
            ("a".to_owned(), Some(picture_of("a"))),
            ("b".to_owned(), Some(picture_of("b"))),
            ("c".to_owned(), Some(picture_of("c"))),
        ],
        "the new one and the ones it had, which stay new in their places"
    );
    let source = test.source(id);
    assert_eq!(ids(&source.skipped_items), ["d"], "still skipped");
    assert_eq!(
        source.skipped_items[0].video.thumbnail_url,
        Some(picture_of("d"))
    );

    // A picture it has is kept, whatever a later read gives or lacks.
    test.reader.pictures.store(false, Ordering::SeqCst);
    test.check(id);
    assert_eq!(pictures(&test)[1].1, Some(picture_of("b")));
}

#[test]
fn a_check_takes_pictures_from_what_it_read_past_its_items_too() {
    let test = Test::new();
    let id = test.add_new(&["b", "c", "old"]);
    // As an X account's check reads: "old" came with the videos, past where the photos stopped, so it isn't listed.
    test.reader.pictures.store(true, Ordering::SeqCst);
    test.reader.lists(&["a", "b", "c"]);
    *lock(&test.reader.also_read) = vec!["old".to_owned(), "older".to_owned()];
    test.check(id);
    let source = test.source(id);
    assert_eq!(
        ids(&source.new_items),
        ["a", "b", "c", "old"],
        "one the source never listed isn't taken from there"
    );
    assert!(
        source
            .new_items
            .iter()
            .all(|item| item.video.thumbnail_url == Some(picture_of(&item.video.video_id)))
    );
}

#[test]
fn a_check_tells_the_reader_once_it_reaches_what_it_knows() {
    let test = Test::new();
    let id = test.add(&["x", "c", "d", "e", "f"], FirstItems::FromNow);
    test.downloaded("b");
    let reached = |listing: &[&str]| {
        test.reader.lists(listing);
        test.check(id);
        lock(&test.reader.reached).take().unwrap()
    };
    // Past "x", pinned, more than three known in a row ("b" downloaded): an Instagram read can stop there.
    assert!(reached(&["n", "x", "b", "c", "d"]));
    // Three known in a row could all be pinned above what's new, so the read goes on.
    assert!(!reached(&["n2", "x", "c", "d", "m"]));
    assert!(!reached(&["n3", "n4"]));
}

#[test]
fn downloading_queues_the_picked_and_skips_the_rest() {
    let test = Test::new();
    let id = test.add_new(&["a", "b", "c"]);
    test.sources
        .edit(
            id,
            None,
            Some(" Channels\\{uploader} ".to_owned()),
            None,
            None,
            None,
        )
        .unwrap();
    assert_eq!(
        test.sources
            .download(id, &[key("a")], &[key("b"), key("c")])
            .unwrap(),
        1
    );
    let source = test.source(id);
    assert!(source.new_items.is_empty());
    assert_eq!(ids(&source.skipped_items), ["b", "c"]);
    let queued = test.queue.items();
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0].video.video_id, "a");
    assert_eq!(
        queued[0].source,
        Some(QueueSource {
            url: CHANNEL.to_owned(),
            kind: ListingKind::Channel,
            name: "Someone".to_owned(),
            site_name: "youtube.com".to_owned(),
            thumbnail_url: None,
            cookie_source: None,
        }),
        "the Queue shows it under the source"
    );
    assert_eq!(
        Path::new(&queued[0].folder),
        test.folder
            .path()
            .join("downloads")
            .join("Channels")
            .join("Someone"),
        "its own folder, inside the download folder"
    );
    assert!(queued[0].folder_chosen, "beats every rule");
    assert!(queued[0].preset.is_some());

    // A skipped item can still be downloaded, and a check never finds it again.
    test.sources.download(id, &[key("c")], &[]).unwrap();
    assert_eq!(ids(&test.source(id).skipped_items), ["b"]);
    test.reader.lists(&["c", "b", "a"]);
    test.check(id);
    assert!(test.new_ids(id).is_empty());
}

#[test]
fn a_check_that_waits_for_a_browser_runs_once_that_one_is_open() {
    let test = Test::new();
    let id = test.add(&["a"], FirstItems::FromNow);
    *lock(&test.reader.failure) = Some(PreviewError::BrowserClosed {
        browser: "Dia".to_owned(),
    });
    test.check(id);
    *lock(&test.reader.failure) = None;
    test.reader.lists(&["b", "a"]);

    test.sources.browser_connected(Some("Zen"));
    assert!(test.source(id).last_error.is_some());

    test.sources.browser_connected(Some("Dia"));
    wait_until("it's checked again", || {
        test.source(id).last_error.is_none()
    });
    assert_eq!(ids(&test.source(id).new_items), ["b"]);
}

#[test]
fn a_failed_check_keeps_its_error_until_one_works() {
    let test = Test::new();
    let id = test.add(&["a"], FirstItems::FromNow);
    *lock(&test.reader.failure) = Some(PreviewError::sign_in("login required".to_owned()));
    test.check(id);
    assert!(matches!(
        test.source(id).last_error,
        Some(PreviewError::SignInRequired { .. })
    ));
    *lock(&test.reader.failure) = None;
    test.reader.lists(&["b", "a"]);
    test.check(id);
    let source = test.source(id);
    assert!(source.last_error.is_none());
    assert_eq!(ids(&source.new_items), ["b"]);
}

#[test]
fn says_who_is_followed_and_when_that_changes() {
    let test = Test::new();
    let changes = || test.listener.followed_changes.load(Ordering::SeqCst);
    assert!(test.sources.followed_creators().is_empty());

    let artist = test.add_at(
        "https://www.pixiv.net/users/11/artworks",
        &["a"],
        FirstItems::FromNow,
    );
    // A tag isn't a creator.
    test.add_at(
        "https://www.pixiv.net/tags/cat/artworks",
        &["b"],
        FirstItems::FromNow,
    );
    let pixiv = listing::creator_of("https://www.pixiv.net/en/users/11").unwrap();
    assert_eq!(
        test.sources.followed_creators(),
        HashSet::from([pixiv.clone()])
    );
    assert_eq!(changes(), 1);

    // A YouTube channel followed by its ID is known by its handle too, which its videos tell.
    test.sources
        .add(NewWatchedSource {
            url: "https://www.youtube.com/channel/UCLA_DiR1FfKNvjuUpBHmylQ/videos".to_owned(),
            kind: ListingKind::Channel,
            name: "NASA".to_owned(),
            custom_name: None,
            site_name: "youtube.com".to_owned(),
            thumbnail_url: None,
            items: vec![ListedVideo {
                video: VideoInfo {
                    account: Some("NASA".to_owned()),
                    ..video("c")
                },
                approximate_date: None,
            }],
            first: FirstItems::FromNow,
            folder: None,
            preset_id: None,
            cookie_source: None,
            resolved_cookies: None,
        })
        .unwrap();
    let followed = test.sources.followed_creators();
    for link in [
        "https://www.youtube.com/@nasa",
        "https://www.youtube.com/channel/UCLA_DiR1FfKNvjuUpBHmylQ",
    ] {
        assert!(followed.contains(&listing::creator_of(link).unwrap()));
    }
    assert_eq!(changes(), 2);

    // Disabled, it's still in Feeds.
    test.sources.set_disabled(artist, true).unwrap();
    assert!(test.sources.followed_creators().contains(&pixiv));
    assert_eq!(changes(), 2);
    test.sources.remove(artist).unwrap();
    assert!(!test.sources.followed_creators().contains(&pixiv));
    assert_eq!(changes(), 3);
}

#[test]
fn removing_forgets_the_source() {
    let test = Test::new();
    let id = test.add_new(&["a"]);
    test.sources.remove(id).unwrap();
    assert!(test.sources.list().unwrap().is_empty());
    assert!(matches!(
        test.sources.check(id),
        Err(WatchedError::NotFound)
    ));
    assert!(matches!(
        test.sources.remove(id),
        Err(WatchedError::NotFound)
    ));
}

#[test]
fn a_source_says_how_many_of_its_items_were_downloaded_and_when_it_last_posted() {
    let test = Test::new();
    test.downloaded("b");
    let dated = |id: &str, exact: Option<&str>, rough: Option<&str>| ListedVideo {
        video: VideoInfo {
            upload_date: exact.map(str::to_owned),
            ..video(id)
        },
        approximate_date: rough.map(str::to_owned),
    };
    let id = test
        .sources
        .add(NewWatchedSource {
            url: CHANNEL.to_owned(),
            kind: ListingKind::Channel,
            name: "Someone".to_owned(),
            custom_name: None,
            site_name: "youtube.com".to_owned(),
            thumbnail_url: None,
            items: vec![
                dated("a", None, Some("2026-11-02")),
                dated("b", Some("2026-11-05"), None),
                dated("c", None, None),
            ],
            first: FirstItems::FromNow,
            folder: None,
            preset_id: None,
            cookie_source: None,
            resolved_cookies: None,
        })
        .unwrap();
    let source = test.source(id);
    assert_eq!(source.downloaded_count, 1);
    assert_eq!(source.latest_post.as_deref(), Some("2026-11-05"));

    test.downloaded("c");
    test.downloaded("not-its-own");
    assert_eq!(test.source(id).downloaded_count, 2);

    let empty = test.add_at(
        "https://www.youtube.com/@empty/videos",
        &[],
        FirstItems::All,
    );
    let source = test.source(empty);
    assert_eq!(source.downloaded_count, 0);
    assert_eq!(source.latest_post, None);
}

#[test]
fn check_all_checks_each_source_once_in_the_order_given() {
    let test = Test::new();
    let first = test.add(&["a"], FirstItems::FromNow);
    let second = test.add_at(
        "https://www.youtube.com/@other/videos",
        &["a"],
        FirstItems::FromNow,
    );
    test.reader.lists(&["n", "a"]);
    test.sources
        .check_many(&[second, 999, first, second])
        .unwrap();
    wait_until("both checks end", || {
        test.reader.reads.load(Ordering::SeqCst) == 2
            && test
                .sources
                .list()
                .unwrap()
                .iter()
                .all(|source| !source.checking)
    });
    assert_eq!(test.new_ids(first), ["n"]);
    assert_eq!(test.new_ids(second), ["n"]);
    assert_eq!(
        test.reader.reads.load(Ordering::SeqCst),
        2,
        "a source asked twice is read once, and one not watched isn't read"
    );
    assert_eq!(
        test.reader.started(),
        ["https://www.youtube.com/@other/videos", CHANNEL],
        "both are on YouTube, so they're read in the order given"
    );
}

#[test]
fn a_check_on_one_site_doesnt_wait_for_one_on_another() {
    const INSTAGRAM: &str = "https://www.instagram.com/someone/posts/";
    let test = Test::new();
    let instagram = test.add_at(INSTAGRAM, &["a"], FirstItems::FromNow);
    let x = test.add_at("https://x.com/someone/media", &["a"], FirstItems::FromNow);
    test.reader.lists(&["n", "a"]);
    test.reader.hold(INSTAGRAM);
    test.sources.check_many(&[instagram, x]).unwrap();
    wait_until("the X account's check ends", || !test.source(x).checking);
    assert_eq!(test.new_ids(x), ["n"]);
    assert!(
        test.source(instagram).checking,
        "the Instagram account's check still runs"
    );
    test.reader.release(INSTAGRAM);
    wait_until("the Instagram account's check ends", || {
        !test.source(instagram).checking
    });
    assert_eq!(test.new_ids(instagram), ["n"]);
}

#[test]
fn checks_on_one_site_run_one_after_the_other() {
    const FIRST: &str = "https://x.com/first/media";
    // twitter.com is X too, so it waits its turn behind x.com.
    const SECOND: &str = "https://twitter.com/second/media";
    let test = Test::new();
    let first = test.add_at(FIRST, &["a"], FirstItems::FromNow);
    let second = test.add_at(SECOND, &["a"], FirstItems::FromNow);
    test.reader.lists(&["n", "a"]);
    test.reader.hold(FIRST);
    test.sources.check_many(&[first, second]).unwrap();
    wait_until("the first check starts", || {
        test.reader.started() == [FIRST]
    });
    thread::sleep(Duration::from_millis(100));
    assert_eq!(
        test.reader.started(),
        [FIRST],
        "the second waits for the first"
    );
    assert!(test.source(second).checking);
    test.reader.release(FIRST);
    wait_until("both checks end", || {
        !test.source(first).checking && !test.source(second).checking
    });
    assert_eq!(test.reader.started(), [FIRST, SECOND]);
    assert_eq!(test.new_ids(second), ["n"]);
}

#[test]
fn downloading_from_every_source_queues_each_with_its_own_choices() {
    let test = Test::new();
    let first = test.add_new(&["a", "shared", "b"]);
    let second = test.add_new_at(
        "https://www.youtube.com/@other/videos",
        &["shared", "c", "d"],
    );
    test.sources
        .edit(second, None, Some("Other".to_owned()), None, None, None)
        .unwrap();
    let added = test
        .sources
        .download_new(&[key("a"), key("shared"), key("c")], &[key("b"), key("d")])
        .unwrap();
    assert_eq!(added, 3, "the item both found is queued once");
    let queued: Vec<(String, bool)> = test
        .queue
        .items()
        .into_iter()
        .map(|item| (item.video.video_id, item.folder_chosen))
        .collect();
    assert_eq!(queued.len(), 3);
    assert!(
        queued.contains(&("c".to_owned(), true)),
        "with its source's folder"
    );
    assert!(queued.contains(&("a".to_owned(), false)));
    assert!(
        queued.contains(&("shared".to_owned(), false)),
        "from the source added first"
    );
    let source_of = |id: &str| {
        test.queue
            .items()
            .into_iter()
            .find(|item| item.video.video_id == id)
            .and_then(|item| item.source)
            .map(|source| source.url)
    };
    assert_eq!(
        source_of("a").as_deref(),
        Some(CHANNEL),
        "the Queue shows each under its own source"
    );
    assert_eq!(source_of("shared").as_deref(), Some(CHANNEL));
    assert_eq!(
        source_of("c").as_deref(),
        Some("https://www.youtube.com/@other/videos")
    );

    let first = test.source(first);
    assert!(first.new_items.is_empty());
    assert_eq!(ids(&first.skipped_items), ["b"]);
    let second = test.source(second);
    assert!(second.new_items.is_empty(), "the shared item left both");
    assert_eq!(ids(&second.skipped_items), ["d"]);
}

#[test]
fn downloading_from_every_source_can_leave_the_rest_new() {
    let test = Test::new();
    let id = test.add_new(&["a", "b"]);
    test.sources.download_new(&[key("b")], &[]).unwrap();
    assert_eq!(test.new_ids(id), ["a"]);
    assert!(test.source(id).skipped_items.is_empty());
}

#[test]
fn skip_all_of_every_source_skips_what_it_shows() {
    let test = Test::new();
    let first = test.add_new(&["a", "shared", "b"]);
    let second = test.add_new_at(
        "https://www.youtube.com/@other/videos",
        &["shared", "c", "d"],
    );
    test.sources
        .skip_new(&[key("a"), key("shared"), key("c")])
        .unwrap();
    assert_eq!(ids(&test.source(first).skipped_items), ["a", "shared"]);
    assert_eq!(test.new_ids(first), ["b"], "what it didn't show stays new");
    assert_eq!(ids(&test.source(second).skipped_items), ["shared", "c"]);
    assert_eq!(test.new_ids(second), ["d"]);
}

#[test]
fn downloading_skips_only_the_items_the_picker_showed() {
    let test = Test::new();
    let id = test.add_new(&["a", "b", "c", "d"]);
    // The picker showed a, b and c (d is another type): a is picked, the rest shown is skipped, d stays new.
    test.sources
        .download(id, &[key("a")], &[key("a"), key("b"), key("c")])
        .unwrap();
    let source = test.source(id);
    assert_eq!(ids(&source.new_items), ["d"]);
    assert_eq!(
        ids(&source.skipped_items),
        ["b", "c"],
        "a picked item is never skipped"
    );
    assert_eq!(test.queue.items().len(), 1);

    // Skip All skips what it's given, only while it's new: the queued item stays queued.
    test.sources.skip(id, &[key("a"), key("d")]).unwrap();
    let source = test.source(id);
    assert!(source.new_items.is_empty());
    assert_eq!(ids(&source.skipped_items), ["b", "c", "d"]);
}

#[test]
fn a_picker_elsewhere_skips_in_the_source_watching_its_listing() {
    let test = Test::new();
    let id = test.add_new(&["a", "b", "c"]);
    let page = test.source(id).url;
    assert!(test.sources.skipped_at(&page).unwrap().is_empty());
    test.sources.skip_at(&page, &[key("b"), key("z")]).unwrap();
    assert_eq!(ids(&test.source(id).skipped_items), ["b"]);
    assert_eq!(test.sources.skipped_at(&page).unwrap(), [key("b")]);
    test.sources
        .skip_at("https://www.youtube.com/@nobody/videos", &[key("a")])
        .unwrap();
    assert!(
        test.sources
            .skipped_at("https://www.youtube.com/@nobody/videos")
            .unwrap()
            .is_empty(),
        "no source watches it"
    );
    assert_eq!(test.new_ids(id), ["a", "c"]);
}

#[test]
fn downloading_from_every_source_skips_only_what_it_showed() {
    let test = Test::new();
    let first = test.add_new(&["a", "b"]);
    let second = test.add_new_at("https://www.youtube.com/@other/videos", &["c", "d"]);
    test.sources.download_new(&[key("a")], &[key("c")]).unwrap();
    assert_eq!(test.new_ids(first), ["b"]);
    assert_eq!(ids(&test.source(second).skipped_items), ["c"]);
    assert_eq!(test.new_ids(second), ["d"]);
}

/// A JPEG's first bytes, which is all `picture::PictureKind` looks at, then `tag`, so two pictures differ.
fn jpeg(tag: &str) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE0];
    bytes.extend_from_slice(tag.as_bytes());
    bytes
}

/// Reads a picture as the site would answer it: a JPEG for any link but `not-a-picture`, a page.
fn read_picture(url: &str) -> Result<Vec<u8>, WatchedError> {
    if url.ends_with("not-a-picture") {
        Ok(b"<!doctype html><title>Not Found</title>".to_vec())
    } else {
        Ok(jpeg(url))
    }
}

const WHOLE: PictureCrop = PictureCrop {
    x: 0.0,
    y: 0.0,
    width: 1.0,
    height: 1.0,
};

impl Test {
    /// Adds an account with its own picture, whose items "a" (with a picture), "b" (a post of two files, each with
    /// its picture) and "c" (none) are listed newest first.
    fn add_with_pictures(&self) -> i64 {
        let post = VideoInfo {
            thumbnail_url: Some(picture_of("b")),
            post_files: (1..=2)
                .map(|number| crate::metadata::PostFile {
                    number,
                    video: false,
                    thumbnail_url: Some(picture_of(&format!("b{number}"))),
                    picked: true,
                    name: None,
                    size: None,
                })
                .collect(),
            ..video("b")
        };
        let items = [
            VideoInfo {
                thumbnail_url: Some(picture_of("a")),
                ..video("a")
            },
            post,
            video("c"),
        ];
        self.sources
            .add(NewWatchedSource {
                url: CHANNEL.to_owned(),
                kind: ListingKind::Account,
                name: "Someone".to_owned(),
                custom_name: None,
                site_name: "youtube.com".to_owned(),
                thumbnail_url: Some(picture_of("avatar")),
                items: items
                    .into_iter()
                    .map(|video| ListedVideo {
                        video,
                        approximate_date: None,
                    })
                    .collect(),
                first: FirstItems::All,
                folder: None,
                preset_id: None,
                cookie_source: None,
                resolved_cookies: None,
            })
            .unwrap()
    }

    fn picture(&self, id: i64) -> Option<SourcePicture> {
        self.source(id).picture
    }

    fn pictures_on_disk(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.folder.path().join("pictures"))
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }
}

#[test]
fn a_sources_pictures_are_its_listings_then_its_items_newest_first() {
    let test = Test::new();
    let id = test.add_with_pictures();
    assert_eq!(
        test.sources.picture_choices(id).unwrap(),
        [
            picture_of("avatar"),
            picture_of("a"),
            // A post's files one by one, rather than its cover, which is the first of them.
            picture_of("b1"),
            picture_of("b2"),
        ]
    );
    assert_eq!(
        test.sources.picture_choices(id + 1),
        Err(WatchedError::NotFound)
    );
}

#[test]
fn a_picked_picture_is_kept_with_its_area_until_the_automatic_one_is_back() {
    let test = Test::new();
    let id = test.add_with_pictures();
    assert_eq!(test.picture(id), None);

    let face = PictureCrop {
        x: 0.25,
        y: 0.1,
        width: 0.5,
        height: 0.4,
    };
    test.sources
        .pick_picture(id, &picture_of("b2"), face, &read_picture)
        .unwrap();
    let picked = test.picture(id).unwrap();
    assert_eq!(picked.crop, face);
    assert_eq!(
        picked.file,
        picture::file_name(id, &jpeg(&picture_of("b2")), picture::PictureKind::Jpeg)
    );
    assert_eq!(test.pictures_on_disk(), std::slice::from_ref(&picked.file));
    assert_eq!(
        test.source(id).thumbnail_url,
        Some(picture_of("avatar")),
        "the listing's picture is still known, for Automatic"
    );

    // Another area of it: the same file.
    test.sources.crop_picture(id, WHOLE).unwrap();
    assert_eq!(
        test.picture(id),
        Some(SourcePicture {
            file: picked.file.clone(),
            crop: WHOLE,
        })
    );

    // Another picture replaces it on the disk too.
    test.sources
        .pick_picture(id, &picture_of("a"), face, &read_picture)
        .unwrap();
    let replaced = test.picture(id).unwrap();
    assert_ne!(replaced.file, picked.file);
    assert_eq!(test.pictures_on_disk(), [replaced.file]);

    // Automatic.
    test.sources.reset_picture(id).unwrap();
    assert_eq!(test.picture(id), None);
    assert!(test.pictures_on_disk().is_empty());
    assert_eq!(
        test.sources.crop_picture(id, face),
        Err(WatchedError::UnknownPicture),
        "there's no picture of its own to crop"
    );
}

#[test]
fn only_a_sources_own_pictures_can_be_picked() {
    let test = Test::new();
    let id = test.add_with_pictures();
    let read_anything =
        |_: &str| -> Result<Vec<u8>, WatchedError> { panic!("only its pictures are read") };
    assert_eq!(
        test.sources
            .pick_picture(id, "https://elsewhere.example/a.jpg", WHOLE, &read_anything),
        Err(WatchedError::UnknownPicture)
    );
    assert_eq!(test.picture(id), None);
}

#[test]
fn a_page_instead_of_a_picture_is_refused_and_leaves_the_picture_as_it_was() {
    let test = Test::new();
    let id = test.add_with_pictures();
    test.sources
        .pick_picture(id, &picture_of("a"), WHOLE, &read_picture)
        .unwrap();
    let kept = test.picture(id);
    let page = |_: &str| read_picture("not-a-picture");
    assert!(matches!(
        test.sources
            .pick_picture(id, &picture_of("b1"), WHOLE, &page),
        Err(WatchedError::PictureUnavailable { .. })
    ));
    let failing = |_: &str| -> Result<Vec<u8>, WatchedError> {
        Err(WatchedError::PictureUnavailable {
            detail: "the site answered 404 Not Found".to_owned(),
        })
    };
    assert!(
        test.sources
            .pick_picture(id, &picture_of("b1"), WHOLE, &failing)
            .is_err()
    );
    assert_eq!(test.picture(id), kept);
    assert_eq!(test.pictures_on_disk().len(), 1);
}

#[test]
fn a_check_keeps_the_picked_picture() {
    let test = Test::new();
    let id = test.add_with_pictures();
    test.sources
        .pick_picture(id, &picture_of("a"), WHOLE, &read_picture)
        .unwrap();
    let picked = test.picture(id);
    *lock(&test.reader.listing) = vec!["d".to_owned(), "a".to_owned()];
    test.check(id);
    assert_eq!(test.picture(id), picked);
}

#[test]
fn stopping_watching_deletes_its_picture_and_opening_deletes_what_no_source_shows() {
    let test = Test::new();
    let id = test.add_with_pictures();
    test.sources
        .pick_picture(id, &picture_of("a"), WHOLE, &read_picture)
        .unwrap();
    let shown = test.picture(id).unwrap().file;
    test.sources.remove(id).unwrap();
    assert!(test.pictures_on_disk().is_empty());

    // Left behind: a picture no source shows, one half written, and a file that isn't one of its pictures.
    let folder = test.folder.path().join("pictures");
    fs::write(folder.join(&shown), b"gone").unwrap();
    fs::write(folder.join("watched-7-0123456789abcdef.png.part"), b"half").unwrap();
    fs::write(folder.join("notes.txt"), b"someone's").unwrap();
    WatchedSources::open(WatchedServices {
        database: Arc::clone(&test.database),
        history: Arc::clone(&test.history),
        queue: Arc::clone(&test.queue),
        presets: Arc::clone(&test.sources.presets),
        settings: Arc::clone(&test.sources.settings),
        reader: test.reader.clone() as Arc<dyn ListingReader>,
        listener: Arc::new(CountingListener::default()),
        pictures_folder: folder,
    });
    assert_eq!(test.pictures_on_disk(), ["notes.txt"]);
}

#[test]
fn an_area_is_kept_inside_its_picture() {
    let checked = |x: f64, y: f64, width: f64, height: f64| {
        PictureCrop {
            x,
            y,
            width,
            height,
        }
        .checked()
    };
    assert_eq!(checked(0.2, 0.3, 0.5, 0.5), checked(0.2, 0.3, 0.5, 0.5));
    assert_eq!(
        checked(0.8, -0.5, 0.5, 2.0),
        PictureCrop {
            x: 0.5,
            y: 0.0,
            width: 0.5,
            height: 1.0,
        }
    );
    assert_eq!(checked(f64::NAN, 0.0, f64::INFINITY, 0.0001).width, 1.0);
    assert_eq!(checked(f64::NAN, 0.0, 1.0, 0.0001).height, 0.01);
    assert_eq!(checked(f64::NAN, 0.0, 1.0, 1.0).x, 0.0);
}

#[test]
fn only_the_names_it_gives_are_pictures() {
    let name = picture::file_name(12, b"picture", picture::PictureKind::Webp);
    assert!(name.starts_with("watched-12-") && name.ends_with(".webp"));
    assert_eq!(
        picture::kind_of_file(&name),
        Some(picture::PictureKind::Webp)
    );
    for refused in [
        "watched-12-0123456789abcdef.exe",
        "watched--0123456789abcdef.jpg",
        "watched-12-0123456789ABCDEF.jpg",
        "watched-12-0123.jpg",
        "../watched-12-0123456789abcdef.jpg",
        "watched-12-0123456789abcdef.jpg/x",
        "youtube-0123456789abcdef.jpg",
    ] {
        assert_eq!(picture::kind_of_file(refused), None, "{refused}");
    }
    assert_eq!(
        picture::PictureKind::of(b"\x89PNG\r\n\x1a\n...."),
        Some(picture::PictureKind::Png)
    );
    assert_eq!(
        picture::PictureKind::of(b"RIFF\0\0\0\0WEBPVP8 "),
        Some(picture::PictureKind::Webp)
    );
    assert_eq!(
        picture::PictureKind::of(b"GIF89a"),
        Some(picture::PictureKind::Gif)
    );
    assert_eq!(picture::PictureKind::of(b"<html>"), None);
}

#[test]
fn a_source_takes_settings_new_items_start_until_it_has_its_own() {
    let test = Test::new();
    let id = test.add_new(&["a"]);
    assert_eq!(test.source(id).new_items_start, None);

    test.sources
        .edit(
            id,
            None,
            Some("Folder".to_owned()),
            None,
            Some(NewItemsStart::Ticked),
            None,
        )
        .unwrap();
    let source = test.source(id);
    assert_eq!(source.new_items_start, Some(NewItemsStart::Ticked));
    assert_eq!(source.folder.as_deref(), Some("Folder"));

    test.sources
        .edit(id, None, None, None, Some(NewItemsStart::Unticked), None)
        .unwrap();
    assert_eq!(
        test.source(id).new_items_start,
        Some(NewItemsStart::Unticked)
    );
    test.sources.edit(id, None, None, None, None, None).unwrap();
    assert_eq!(test.source(id).new_items_start, None);

    // A choice from a newer version is taken as none: Settings' applies.
    test.database
        .lock()
        .execute(
            "UPDATE watched_sources SET new_items_start = 'askEachTime' WHERE id = ?1",
            [id],
        )
        .unwrap();
    assert_eq!(test.source(id).new_items_start, None);
}

#[test]
fn a_sources_unpack_archives_is_read_when_its_downloads_run() {
    let test = Test::new();
    let id = test.add_new(&["a"]);
    assert_eq!(test.source(id).unpack, None);
    let ran = |times: usize| {
        wait_until("the download ran", || {
            test.runner.unpacked_to().len() == times
                && test
                    .queue
                    .items()
                    .iter()
                    .all(|item| item.state == crate::downloads::QueueState::Failed)
        });
        test.runner.unpacked_to()[times - 1]
    };

    test.sources
        .edit(id, None, None, None, None, Some(RuleUnpacking::InPlace))
        .unwrap();
    assert_eq!(test.source(id).unpack, Some(RuleUnpacking::InPlace));
    test.sources.download(id, &[key("a")], &[]).unwrap();
    assert_eq!(
        ran(1),
        Some(UnpackPlace::InPlace),
        "the source's own choice"
    );
    let item = test.queue.items()[0].id;

    test.sources
        .edit(id, None, None, None, None, Some(RuleUnpacking::Off))
        .unwrap();
    test.queue.retry(item).unwrap();
    assert_eq!(
        ran(2),
        None,
        "a change reaches the download waiting: it's asked when it runs"
    );

    test.sources.edit(id, None, None, None, None, None).unwrap();
    assert_eq!(test.source(id).unpack, None);
    test.queue.retry(item).unwrap();
    assert_eq!(ran(3), Some(UnpackPlace::Smart), "Default: Settings' place");

    // A choice from a newer version is taken as none: the rules and Settings decide.
    test.database
        .lock()
        .execute(
            "UPDATE watched_sources SET unpack = 'askEachTime' WHERE id = ?1",
            [id],
        )
        .unwrap();
    assert_eq!(test.source(id).unpack, None);

    test.sources
        .edit(
            id,
            None,
            None,
            None,
            None,
            Some(RuleUnpacking::ArchiveFolder),
        )
        .unwrap();
    test.sources.remove(id).unwrap();
    test.queue.retry(item).unwrap();
    assert_eq!(
        ran(4),
        Some(UnpackPlace::Smart),
        "once it's no longer watched, its downloads follow Settings again"
    );
}

#[test]
fn a_custom_name_survives_checks_and_clears_back_to_the_sites_name() {
    let test = Test::new();
    let id = test
        .sources
        .add(NewWatchedSource {
            url: CHANNEL.to_owned(),
            kind: ListingKind::Channel,
            name: "Someone".to_owned(),
            custom_name: Some("  My Channel  ".to_owned()),
            site_name: "youtube.com".to_owned(),
            thumbnail_url: None,
            items: vec![ListedVideo {
                video: video("a"),
                approximate_date: None,
            }],
            first: FirstItems::All,
            folder: None,
            preset_id: None,
            cookie_source: None,
            resolved_cookies: None,
        })
        .unwrap();
    let source = test.source(id);
    assert_eq!(source.name, "Someone");
    assert_eq!(source.custom_name.as_deref(), Some("My Channel"));
    assert_eq!(
        test.queue.items()[0]
            .source
            .as_ref()
            .map(|source| source.name.as_str()),
        Some("My Channel")
    );

    // Checks update the site's name without clobbering the custom name.
    test.reader.lists(&["b", "a"]);
    test.check(id);
    let source = test.source(id);
    assert_eq!(source.name, "Renamed Channel");
    assert_eq!(source.custom_name.as_deref(), Some("My Channel"));

    // Editing changes or clears the custom name.
    test.sources
        .edit(id, Some("Another Name".to_owned()), None, None, None, None)
        .unwrap();
    assert_eq!(test.source(id).custom_name.as_deref(), Some("Another Name"));
    test.sources
        .edit(id, Some("   ".to_owned()), None, None, None, None)
        .unwrap();
    assert_eq!(test.source(id).custom_name, None);
}

fn locked_video(id: &str, fee: u32) -> VideoInfo {
    VideoInfo {
        fanbox: Some(crate::metadata::FanboxDetails { fee, locked: true }),
        ..video(id)
    }
}

#[test]
fn checks_keep_locked_posts_apart_and_unlock_them_when_accessible() {
    let test = Test::new();
    let id = test.add(&["old"], FirstItems::FromNow);

    // Check finds one open post and three locked posts: only the open one counts as new.
    test.reader
        .lists(&["open", "lock1", "lock2", "lock3", "old"]);
    test.reader
        .set_locked(&[("lock1", 500), ("lock2", 1000), ("lock3", 500)]);
    test.check(id);
    assert_eq!(test.new_ids(id), ["open"]);
    assert_eq!(test.locked_ids(id), ["lock1", "lock2", "lock3"]);
    assert_eq!(test.sources.new_count(), 1);

    // Skipping or confirming new items leaves locked items untouched in Requires Subscription.
    test.sources.skip(id, &[key("open")]).unwrap();
    assert!(test.new_ids(id).is_empty());
    assert_eq!(test.skipped_ids(id), ["open"]);
    assert_eq!(test.locked_ids(id), ["lock1", "lock2", "lock3"]);

    // Subsequent check where locked posts are still locked stops at known ground.
    test.check(id);
    assert_eq!(*lock(&test.reader.reached), Some(true));
    assert_eq!(test.locked_ids(id), ["lock1", "lock2", "lock3"]);

    // Once the user subscribes and a check returns lock1 and lock2 unlocked, they promote to New with refreshed
    // metadata while lock3 stays in Requires Subscription.
    test.reader.set_locked(&[("lock3", 500)]);
    test.check(id);
    assert_eq!(*lock(&test.reader.reached), Some(false));
    assert_eq!(test.new_ids(id), ["lock1", "lock2"]);
    assert_eq!(test.locked_ids(id), ["lock3"]);
    assert_eq!(test.sources.new_count(), 2);
    assert!(
        test.source(id)
            .new_items
            .iter()
            .all(|item| !item.video.is_locked())
    );
}

#[test]
fn locked_items_can_be_downloaded_or_skipped_without_touching_others() {
    let test = Test::new();
    let first = test.add_at(
        "https://www.fanbox.cc/@one/posts",
        &["old1"],
        FirstItems::FromNow,
    );
    let second = test.add_at(
        "https://www.fanbox.cc/@two/posts",
        &["old2"],
        FirstItems::FromNow,
    );

    test.reader.lists(&["a", "b", "shared", "old1"]);
    test.reader
        .set_locked(&[("a", 500), ("b", 1000), ("shared", 500)]);
    test.check(first);

    test.reader.lists(&["shared", "c", "old2"]);
    test.reader.set_locked(&[("shared", 500), ("c", 500)]);
    test.check(second);

    // Single-source skip_locked moves only the chosen items to Skipped Before.
    test.sources.skip_locked(first, &[key("b")]).unwrap();
    assert_eq!(test.skipped_ids(first), ["b"]);
    assert_eq!(test.locked_ids(first), ["a", "shared"]);

    // Single-source download with no skipped list queues picked locked items and keeps the rest in Locked.
    assert_eq!(test.sources.download(first, &[key("a")], &[]).unwrap(), 1);
    assert_eq!(test.locked_ids(first), ["shared"]);
    assert_eq!(test.queued_ids(), ["a"]);

    // Cross-source download_locked deduplicates shared posts, leaves unticked locked items in Locked, and clears
    // matching items across sources.
    assert_eq!(test.sources.download_locked(&[key("shared")]).unwrap(), 1);
    assert!(test.locked_ids(first).is_empty());
    assert_eq!(test.locked_ids(second), ["c"]);
    assert_eq!(test.queued_ids(), ["a", "shared"]);

    // Cross-source skip_locked_all moves remaining chosen locked items to Skipped Before.
    test.sources.skip_locked_all(&[key("c")]).unwrap();
    assert!(test.locked_ids(second).is_empty());
    assert_eq!(test.skipped_ids(second), ["c"]);
}

#[test]
fn skipped_locked_post_refreshes_when_unlocked_without_reappearing_as_new() {
    let test = Test::new();
    let id = test.add(&["old"], FirstItems::FromNow);

    test.reader.lists(&["lock1", "old"]);
    test.reader.set_locked(&[("lock1", 500)]);
    test.check(id);
    test.sources.skip_locked(id, &[key("lock1")]).unwrap();
    assert_eq!(test.skipped_ids(id), ["lock1"]);
    assert!(test.source(id).skipped_items[0].video.is_locked());

    test.reader.set_locked(&[]);
    test.check(id);
    assert!(test.new_ids(id).is_empty());
    assert!(test.locked_ids(id).is_empty());
    assert_eq!(test.skipped_ids(id), ["lock1"]);
    assert!(!test.source(id).skipped_items[0].video.is_locked());
}

#[test]
fn unlocked_locked_item_already_downloaded_does_not_reenter_new() {
    let test = Test::new();
    let id = test.add(&["old"], FirstItems::FromNow);

    test.reader.lists(&["lock1", "old"]);
    test.reader.set_locked(&[("lock1", 500)]);
    test.check(id);
    assert_eq!(test.locked_ids(id), ["lock1"]);

    // User downloads it elsewhere (e.g. direct post URL), then subscribes and checks again.
    test.downloaded("lock1");
    test.reader.set_locked(&[]);
    test.check(id);
    assert!(test.locked_ids(id).is_empty());
    assert!(test.new_ids(id).is_empty());
}

#[test]
fn adding_source_with_latest_or_all_keeps_locked_posts_out_of_queue() {
    let test = Test::new();
    let latest_id = test
        .sources
        .add(NewWatchedSource {
            url: "https://www.fanbox.cc/@latest/posts".to_owned(),
            kind: ListingKind::Account,
            name: "Latest".to_owned(),
            custom_name: None,
            site_name: "fanbox.cc".to_owned(),
            thumbnail_url: None,
            items: vec![
                ListedVideo {
                    video: locked_video("locked1", 500),
                    approximate_date: None,
                },
                ListedVideo {
                    video: video("open1"),
                    approximate_date: None,
                },
                ListedVideo {
                    video: locked_video("locked2", 500),
                    approximate_date: None,
                },
            ],
            first: FirstItems::Latest { count: 2 },
            folder: None,
            preset_id: None,
            cookie_source: None,
            resolved_cookies: None,
        })
        .unwrap();
    assert_eq!(test.queued_ids(), ["open1"]);
    assert_eq!(test.locked_ids(latest_id), ["locked1"]);

    let all_id = test
        .sources
        .add(NewWatchedSource {
            url: "https://www.fanbox.cc/@all/posts".to_owned(),
            kind: ListingKind::Account,
            name: "All".to_owned(),
            custom_name: None,
            site_name: "fanbox.cc".to_owned(),
            thumbnail_url: None,
            items: vec![
                ListedVideo {
                    video: locked_video("locked3", 500),
                    approximate_date: None,
                },
                ListedVideo {
                    video: video("open2"),
                    approximate_date: None,
                },
            ],
            first: FirstItems::All,
            folder: None,
            preset_id: None,
            cookie_source: None,
            resolved_cookies: None,
        })
        .unwrap();
    assert_eq!(test.queued_ids(), ["open1", "open2"]);
    assert_eq!(test.locked_ids(all_id), ["locked3"]);

    let from_now_id = test
        .sources
        .add(NewWatchedSource {
            url: "https://www.fanbox.cc/@fromnow/posts".to_owned(),
            kind: ListingKind::Account,
            name: "From Now".to_owned(),
            custom_name: None,
            site_name: "fanbox.cc".to_owned(),
            thumbnail_url: None,
            items: vec![ListedVideo {
                video: locked_video("locked4", 500),
                approximate_date: None,
            }],
            first: FirstItems::FromNow,
            folder: None,
            preset_id: None,
            cookie_source: None,
            resolved_cookies: None,
        })
        .unwrap();
    assert!(test.locked_ids(from_now_id).is_empty());
}

#[test]
fn download_new_also_clears_matching_locked_copies_on_other_sources() {
    let test = Test::new();
    let creator = test.add_at(
        "https://www.fanbox.cc/@creator/posts",
        &["old1"],
        FirstItems::FromNow,
    );
    let feed = test.add_at("https://www.fanbox.cc/home", &["old2"], FirstItems::FromNow);

    test.reader.lists(&["post1", "old1"]);
    test.reader.set_locked(&[("post1", 500)]);
    test.check(creator);
    assert_eq!(test.locked_ids(creator), ["post1"]);

    // Feed is checked after subscribing, so post1 is New there.
    test.reader.lists(&["post1", "old2"]);
    test.reader.set_locked(&[]);
    test.check(feed);
    assert_eq!(test.new_ids(feed), ["post1"]);

    assert_eq!(test.sources.download_new(&[key("post1")], &[]).unwrap(), 1);
    assert!(test.new_ids(feed).is_empty());
    assert!(test.locked_ids(creator).is_empty());
}

#[test]
fn persisted_ticks_survive_reopen_and_sync_across_sources_in_same_bucket() {
    let folder = tempfile::tempdir().unwrap();
    let db_path = folder.path().join("tsundoku.db");
    let settings = Arc::new(SettingsStore::open(folder.path().join("settings.json")).unwrap());
    let downloads = folder.path().join("downloads").display().to_string();
    settings
        .update(|settings| {
            settings.downloads.cookies_browser = None;
            settings.downloads.folder = Some(downloads.clone());
            settings.downloads.at_once = 1;
        })
        .unwrap();
    let reader = Arc::new(FakeReader::default());

    let open_sources = || {
        let database = Arc::new(Database::open(&db_path).unwrap());
        let history = Arc::new(
            History::new(Arc::clone(&database), folder.path().join("archive.txt")).unwrap(),
        );
        let presets = Arc::new(PresetManager::new(Arc::clone(&settings)));
        let queue = DownloadQueue::open(QueueServices {
            database: Arc::clone(&database),
            history: Arc::clone(&history),
            tools: Arc::new(ToolManager::new(
                DataPaths::new(folder.path().to_path_buf()),
                Arc::clone(&settings),
                "0.0.0".to_owned(),
            )),
            presets: Arc::clone(&presets),
            settings: Arc::clone(&settings),
            logs_folder: folder.path().join("logs"),
            runner: Arc::new(FailingRunner::default()) as Arc<dyn JobRunner>,
            listener: Arc::new(NoQueueEvents),
            source_choices: Arc::new(WatchedChoices::new(Arc::clone(&database))),
        })
        .unwrap();
        WatchedSources::open(WatchedServices {
            database,
            history,
            queue,
            presets,
            settings: Arc::clone(&settings),
            reader: reader.clone() as Arc<dyn ListingReader>,
            listener: Arc::new(CountingListener::default()),
            pictures_folder: folder.path().join("pictures"),
        })
    };

    let (first_id, second_id) = {
        let sources = open_sources();
        let first_id = sources
            .add(NewWatchedSource {
                url: "https://www.youtube.com/@first/videos".to_owned(),
                kind: ListingKind::Channel,
                name: "First".to_owned(),
                custom_name: None,
                site_name: "youtube.com".to_owned(),
                thumbnail_url: None,
                items: vec![
                    ListedVideo {
                        video: video("old_a"),
                        approximate_date: None,
                    },
                    ListedVideo {
                        video: video("shared"),
                        approximate_date: None,
                    },
                ],
                first: FirstItems::FromNow,
                folder: None,
                preset_id: None,
                cookie_source: None,
                resolved_cookies: None,
            })
            .unwrap();
        let second_id = sources
            .add(NewWatchedSource {
                url: "https://www.youtube.com/@second/videos".to_owned(),
                kind: ListingKind::Channel,
                name: "Second".to_owned(),
                custom_name: None,
                site_name: "youtube.com".to_owned(),
                thumbnail_url: None,
                items: vec![ListedVideo {
                    video: video("shared"),
                    approximate_date: None,
                }],
                first: FirstItems::FromNow,
                folder: None,
                preset_id: None,
                cookie_source: None,
                resolved_cookies: None,
            })
            .unwrap();
        sources
            .store
            .set_state(first_id, &[key("shared"), key("old_a")], ItemState::New)
            .unwrap();
        sources
            .store
            .set_state(second_id, &[key("shared")], ItemState::New)
            .unwrap();

        // Discover one locked item on First as well.
        sources
            .store
            .insert_items(
                first_id,
                &[StoredItem {
                    video: locked_video("locked1", 500),
                    approximate_date: None,
                    state: ItemState::Locked,
                    first_seen_at: 1,
                    position: -10,
                    picked: None,
                }],
                "First",
                None,
            )
            .unwrap();
        // Move old_a to Skipped to test Skipped persistence separately from New.
        sources.skip(first_id, &[key("old_a")]).unwrap();

        sources
            .set_picked(
                WatchedPickerBucket::New,
                &[WatchedTickChange {
                    key: key("shared"),
                    picked: Some(false),
                }],
            )
            .unwrap();
        sources
            .set_picked(
                WatchedPickerBucket::Locked,
                &[WatchedTickChange {
                    key: key("locked1"),
                    picked: Some(true),
                }],
            )
            .unwrap();
        sources
            .set_picked(
                WatchedPickerBucket::Skipped,
                &[WatchedTickChange {
                    key: key("old_a"),
                    picked: Some(true),
                }],
            )
            .unwrap();
        (first_id, second_id)
    };

    // Reopen from the same on-disk SQLite file (simulates app restart) and check synced state.
    let reopened = open_sources();
    let list = reopened.list().unwrap();
    let first = list.iter().find(|s| s.id == first_id).unwrap();
    let second = list.iter().find(|s| s.id == second_id).unwrap();

    assert_eq!(first.new_items[0].picked, Some(false));
    assert_eq!(second.new_items[0].picked, Some(false));
    assert_eq!(first.locked_items[0].picked, Some(true));
    assert_eq!(first.skipped_items[0].picked, Some(true));

    // Clearing back to None (Undo) removes the override across both synced New rows without touching Skipped.
    reopened
        .set_picked(
            WatchedPickerBucket::New,
            &[WatchedTickChange {
                key: key("shared"),
                picked: None,
            }],
        )
        .unwrap();
    let list_after_undo = reopened.list().unwrap();
    assert_eq!(
        list_after_undo
            .iter()
            .find(|s| s.id == first_id)
            .unwrap()
            .new_items[0]
            .picked,
        None
    );
    assert_eq!(
        list_after_undo
            .iter()
            .find(|s| s.id == second_id)
            .unwrap()
            .new_items[0]
            .picked,
        None
    );
    assert_eq!(
        list_after_undo
            .iter()
            .find(|s| s.id == first_id)
            .unwrap()
            .skipped_items[0]
            .picked,
        Some(true)
    );
}

#[test]
fn download_and_skip_clear_picked_only_for_acted_items() {
    let test = Test::new();
    let id = test.add_new(&["a", "b", "hidden"]);
    test.sources
        .set_picked(
            WatchedPickerBucket::New,
            &[
                WatchedTickChange {
                    key: key("a"),
                    picked: Some(true),
                },
                WatchedTickChange {
                    key: key("b"),
                    picked: Some(false),
                },
                WatchedTickChange {
                    key: key("hidden"),
                    picked: Some(true),
                },
            ],
        )
        .unwrap();

    // Act only on "a" and "b" (leaving "hidden" untouched, as an active type filter would).
    assert_eq!(
        test.sources.download(id, &[key("a")], &[key("b")]).unwrap(),
        1
    );

    let source = test.source(id);
    // "hidden" stayed in New and kept its persisted picked: Some(true).
    assert_eq!(source.new_items.len(), 1);
    assert_eq!(source.new_items[0].video.video_id, "hidden");
    assert_eq!(source.new_items[0].picked, Some(true));
    // "b" moved to Skipped and had its New picked override cleared to None.
    assert_eq!(source.skipped_items.len(), 1);
    assert_eq!(source.skipped_items[0].video.video_id, "b");
    assert_eq!(source.skipped_items[0].picked, None);

    // Locked ticks clear when skipped/downloaded from Requires Subscription.
    test.sources
        .store
        .insert_items(
            id,
            &[
                StoredItem {
                    video: locked_video("l1", 500),
                    approximate_date: None,
                    state: ItemState::Locked,
                    first_seen_at: 1,
                    position: -2,
                    picked: None,
                },
                StoredItem {
                    video: locked_video("l2", 500),
                    approximate_date: None,
                    state: ItemState::Locked,
                    first_seen_at: 1,
                    position: -1,
                    picked: None,
                },
            ],
            "Someone",
            None,
        )
        .unwrap();
    test.sources
        .set_picked(
            WatchedPickerBucket::Locked,
            &[
                WatchedTickChange {
                    key: key("l1"),
                    picked: Some(true),
                },
                WatchedTickChange {
                    key: key("l2"),
                    picked: Some(true),
                },
            ],
        )
        .unwrap();
    test.sources.skip_locked(id, &[key("l1")]).unwrap();
    let after_locked_skip = test.source(id);
    assert_eq!(after_locked_skip.locked_items.len(), 1);
    assert_eq!(after_locked_skip.locked_items[0].video.video_id, "l2");
    assert_eq!(after_locked_skip.locked_items[0].picked, Some(true));
    let skipped_l1 = after_locked_skip
        .skipped_items
        .iter()
        .find(|item| item.video.video_id == "l1")
        .unwrap();
    assert_eq!(skipped_l1.picked, None);
}

#[test]
fn check_preserves_existing_picked_and_discarded_overrides() {
    let test = Test::new();
    let id = test.add_new(&["old1"]);
    test.sources
        .store
        .insert_items(
            id,
            &[
                StoredItem {
                    video: video("kept_selected"),
                    approximate_date: None,
                    state: ItemState::New,
                    first_seen_at: 1,
                    position: -3,
                    picked: None,
                },
                StoredItem {
                    video: video("kept_discarded"),
                    approximate_date: None,
                    state: ItemState::New,
                    first_seen_at: 1,
                    position: -2,
                    picked: None,
                },
                StoredItem {
                    video: locked_video("unlocks", 500),
                    approximate_date: None,
                    state: ItemState::Locked,
                    first_seen_at: 1,
                    position: -1,
                    picked: None,
                },
            ],
            "Someone",
            None,
        )
        .unwrap();

    test.sources
        .set_picked(
            WatchedPickerBucket::New,
            &[
                WatchedTickChange {
                    key: key("kept_selected"),
                    picked: Some(true),
                },
                WatchedTickChange {
                    key: key("kept_discarded"),
                    picked: Some(false),
                },
            ],
        )
        .unwrap();
    test.sources
        .set_picked(
            WatchedPickerBucket::Locked,
            &[WatchedTickChange {
                key: key("unlocks"),
                picked: Some(true),
            }],
        )
        .unwrap();

    // Check finds "brand_new" AND sees "unlocks" now unlocked while "kept_selected" / "kept_discarded" stay New.
    test.reader.lists(&[
        "brand_new",
        "unlocks",
        "kept_selected",
        "kept_discarded",
        "old1",
    ]);
    test.reader.set_locked(&[]);
    test.check(id);

    let after = test.source(id);
    let pick_of = |video_id: &str| {
        after
            .new_items
            .iter()
            .find(|item| item.video.video_id == video_id)
            .expect("item should be in new_items")
            .picked
    };
    assert_eq!(pick_of("kept_selected"), Some(true));
    assert_eq!(pick_of("kept_discarded"), Some(false));
    assert_eq!(pick_of("brand_new"), None);
    // Previously locked item transitioned state -> New and cleared its Locked override.
    assert_eq!(pick_of("unlocks"), None);
}

#[test]
fn streams_watched_check_progress_events_and_clears_at_end() {
    let test = Test::new();
    let id = test.add(&["a"], FirstItems::FromNow);
    *lock(&test.reader.progress) = vec![
        ListingProgress::ReadingProfile,
        ListingProgress::ReadingPage {
            page: 1,
            total_pages: Some(2),
            approximate: true,
            items: None,
            total_items: Some(50),
        },
    ];
    test.reader.lists(&["b", "a"]);
    lock(&test.listener.progress_events).clear();

    test.check(id);

    let events = lock(&test.listener.progress_events);
    assert_eq!(
        *events,
        vec![
            WatchedProgressEvent {
                id,
                progress: Some(ListingProgress::Connecting),
            },
            WatchedProgressEvent {
                id,
                progress: Some(ListingProgress::ReadingProfile),
            },
            WatchedProgressEvent {
                id,
                progress: Some(ListingProgress::ReadingPage {
                    page: 1,
                    total_pages: Some(2),
                    approximate: true,
                    items: None,
                    total_items: Some(50),
                }),
            },
            WatchedProgressEvent { id, progress: None },
        ]
    );
}

#[test]
fn scheduled_check_skips_recent_and_held_sources_and_emits_one_summary() {
    use crate::settings::{ManualCheckSchedule, WatchedSchedule, WatchedSettings};

    let test = Test::new();
    let now = now_seconds();
    let due_yt = test.add_at(
        "https://www.youtube.com/@alpha/videos",
        &["a1"],
        FirstItems::FromNow,
    );
    let due_ig = test.add_at(
        "https://www.instagram.com/bravo/",
        &["b1"],
        FirstItems::FromNow,
    );
    let recent_yt = test.add_at(
        "https://www.youtube.com/@recent/videos",
        &["r1"],
        FirstItems::FromNow,
    );
    let held_x = test.add_at("https://x.com/charlie/media", &["x1"], FirstItems::FromNow);

    // Put the first two and the X source past the 3-hour mark, leave `recent_yt` fresh, and rate-limit x.com.
    let overdue_time = now - 4 * 3600;
    test.sources
        .store
        .set_checked(due_yt, overdue_time, None)
        .unwrap();
    test.sources
        .store
        .set_checked(due_ig, overdue_time, None)
        .unwrap();
    test.sources
        .store
        .set_checked(held_x, overdue_time, None)
        .unwrap();
    test.sources
        .store
        .set_checked(recent_yt, now - 300, None)
        .unwrap();
    test.queue.slow_down("https://x.com/charlie/media");

    test.reader
        .lists_for("https://www.youtube.com/@alpha/videos", &["a3", "a2", "a1"]);
    test.reader
        .lists_for("https://www.instagram.com/bravo/", &["b2", "b1"]);
    test.reader
        .lists_for("https://www.youtube.com/@recent/videos", &["r2", "r1"]);

    test.sources
        .set_options(WatchedSettings {
            schedule: WatchedSchedule::Manual {
                schedule: ManualCheckSchedule::Every { hours: 3 },
            },
            ..WatchedSettings::default()
        })
        .unwrap();

    let queued = test.sources.run_scheduled_due();
    assert_eq!(queued, 2);

    // Wait for both asynchronous checks to finish cleanly.
    wait_until("the scheduled checks end", || {
        !test
            .sources
            .list()
            .unwrap()
            .iter()
            .any(|source| source.checking)
            && !lock(&test.listener.scheduled_summaries).is_empty()
    });

    assert_eq!(test.reader.reads.load(Ordering::SeqCst), 2);
    assert!(test.listener.scheduled_changes.load(Ordering::SeqCst) >= 2);
    let summaries = lock(&test.listener.scheduled_summaries).clone();
    assert_eq!(
        summaries,
        vec![ScheduledCheckSummary {
            new_items: 3,
            sources: 2
        }]
    );
    assert_eq!(test.source(due_yt).new_items.len(), 2);
    assert_eq!(test.source(due_ig).new_items.len(), 1);
    assert!(test.source(recent_yt).new_items.is_empty());
    assert!(test.source(held_x).new_items.is_empty());
}

#[test]
fn scheduled_check_respects_pause_and_clears_pause_when_toggled() {
    use crate::settings::{ManualCheckSchedule, WatchedSchedule, WatchedSettings};

    let test = Test::new();
    let now = now_seconds();
    let id = test.add(&["a1"], FirstItems::FromNow);
    test.sources
        .store
        .set_checked(id, now - 4 * 3600, None)
        .unwrap();
    test.reader.lists(&["a2", "a1"]);

    let enabled = WatchedSettings {
        schedule: WatchedSchedule::Manual {
            schedule: ManualCheckSchedule::Every { hours: 1 },
        },
        ..WatchedSettings::default()
    };
    test.sources.set_options(enabled.clone()).unwrap();
    test.sources.set_schedule_paused(true).unwrap();
    assert!(test.settings.get().paused.watched);
    assert_eq!(test.sources.run_scheduled_due(), 0);

    // Turning schedule Off and back On clears Pause Everything's pause of it.
    test.sources
        .set_options(WatchedSettings {
            schedule: WatchedSchedule::Off,
            ..enabled.clone()
        })
        .unwrap();
    assert!(!test.settings.get().paused.watched);

    test.sources.set_options(enabled.clone()).unwrap();
    assert_eq!(test.sources.run_scheduled_due(), 1);
    wait_until("the check ends", || !test.source(id).checking);
    assert_eq!(test.source(id).new_items.len(), 1);
}

#[test]
fn scheduled_check_records_error_quietly_without_summary() {
    use crate::settings::{ManualCheckSchedule, WatchedSchedule, WatchedSettings};

    let test = Test::new();
    let now = now_seconds();
    let id = test.add(&["a1"], FirstItems::FromNow);
    test.sources
        .store
        .set_checked(id, now - 4 * 3600, None)
        .unwrap();
    *lock(&test.reader.failure) = Some(PreviewError::Unavailable {
        detail: "network timeout".to_owned(),
    });
    test.sources
        .set_options(WatchedSettings {
            schedule: WatchedSchedule::Manual {
                schedule: ManualCheckSchedule::Every { hours: 1 },
            },
            ..WatchedSettings::default()
        })
        .unwrap();

    assert_eq!(test.sources.run_scheduled_due(), 1);
    wait_until("the check ends", || !test.source(id).checking);
    assert!(test.source(id).last_error.is_some());
    assert!(lock(&test.listener.scheduled_summaries).is_empty());
    // Wait until the next interval rather than hammering on the next scheduler poll.
    assert_eq!(test.sources.run_scheduled_due(), 0);
}

#[test]
fn a_check_that_waits_for_a_browser_isnt_one_made_and_isnt_tried_over_and_over() {
    use crate::settings::{CookiesBrowser, ManualCheckSchedule, WatchedSchedule, WatchedSettings};

    let test = Test::new();
    let id = test.add(&["a1"], FirstItems::FromNow);
    let checked = now_seconds() - 4 * 3600;
    test.sources.store.set_checked(id, checked, None).unwrap();
    let dia = CookieSource::from_parts(Some(CookiesBrowser::Dia), None, None);
    test.sources.set_cookie_source(id, dia).unwrap();
    *lock(&test.reader.failure) = Some(PreviewError::BrowserClosed {
        browser: "Dia".to_owned(),
    });
    test.sources
        .set_options(WatchedSettings {
            schedule: WatchedSchedule::Manual {
                schedule: ManualCheckSchedule::Every { hours: 1 },
            },
            ..WatchedSettings::default()
        })
        .unwrap();

    // The first one says what it waits for, and the next ones aren't made.
    assert_eq!(test.sources.run_scheduled_due(), 1);
    wait_until("the check ends", || !test.source(id).checking);
    let source = test.source(id);
    assert!(matches!(
        source.last_error,
        Some(PreviewError::BrowserClosed { .. })
    ));
    assert_eq!(source.last_checked_at, Some(checked));
    assert_eq!(test.sources.run_scheduled_due(), 0);

    // It no longer needs that browser: it's as due as it was.
    *lock(&test.reader.failure) = None;
    test.sources.set_cookie_source(id, None).unwrap();
    assert_eq!(test.sources.run_scheduled_due(), 1);
    wait_until("the check ends", || !test.source(id).checking);
    assert!(test.source(id).last_error.is_none());
}

#[test]
fn scheduler_thread_runs_after_settle_and_stops_on_drop() {
    use crate::settings::{ManualCheckSchedule, WatchedSchedule, WatchedSettings};

    let test = Test::new();
    let now = now_seconds();
    let id = test.add(&["a1"], FirstItems::FromNow);
    test.sources
        .store
        .set_checked(id, now - 4 * 3600, None)
        .unwrap();
    test.reader.lists(&["a2", "a1"]);
    test.sources
        .set_options(WatchedSettings {
            schedule: WatchedSchedule::Manual {
                schedule: ManualCheckSchedule::Every { hours: 1 },
            },
            ..WatchedSettings::default()
        })
        .unwrap();

    test.sources.start_scheduler(Duration::from_millis(20));

    wait_until("the scheduler runs the overdue check", || {
        !test.source(id).new_items.is_empty()
            && !lock(&test.listener.scheduled_summaries).is_empty()
    });
    assert_eq!(
        *lock(&test.listener.scheduled_summaries),
        vec![ScheduledCheckSummary {
            new_items: 1,
            sources: 1
        }]
    );
}

#[test]
fn disabling_sources_and_sites_independently_skips_batch_and_scheduled_checks() {
    use crate::settings::{ManualCheckSchedule, WatchedSchedule, WatchedSettings};

    let test = Test::new();
    let now = now_seconds();
    let id_a = test.add(&["a1"], FirstItems::FromNow);
    let id_b = test
        .sources
        .add(NewWatchedSource {
            url: "https://example.org/b".to_owned(),
            kind: ListingKind::Channel,
            name: "Channel B".to_owned(),
            custom_name: None,
            site_name: "youtube.com".to_owned(),
            thumbnail_url: None,
            folder: None,
            preset_id: None,
            items: vec![ListedVideo {
                video: video("b1"),
                approximate_date: None,
            }],
            first: FirstItems::FromNow,
            cookie_source: None,
            resolved_cookies: None,
        })
        .unwrap();
    let id_c = test
        .sources
        .add(NewWatchedSource {
            url: "https://other.org/c".to_owned(),
            kind: ListingKind::Channel,
            name: "Channel C".to_owned(),
            custom_name: None,
            site_name: "vimeo.com".to_owned(),
            thumbnail_url: None,
            folder: None,
            preset_id: None,
            items: vec![ListedVideo {
                video: video("c1"),
                approximate_date: None,
            }],
            first: FirstItems::FromNow,
            cookie_source: None,
            resolved_cookies: None,
        })
        .unwrap();

    for id in [id_a, id_b, id_c] {
        test.sources
            .store
            .set_checked(id, now - 4 * 3600, None)
            .unwrap();
    }

    assert!(matches!(
        test.sources.set_disabled(999_999, true),
        Err(WatchedError::NotFound)
    ));

    // Disable Channel A individually, then disable youtube.com (which covers A & B).
    test.sources.set_disabled(id_a, true).unwrap();
    assert!(test.source(id_a).disabled);
    assert!(!test.source(id_b).disabled);

    test.sources.set_site_disabled("youtube.com", true).unwrap();
    assert_eq!(test.sources.options().disabled_sites, vec!["youtube.com"]);

    // Batch check_many skips A and B (youtube.com), only checking C (vimeo.com).
    test.reader.lists(&["new_c", "c1"]);
    test.sources.check_many(&[id_a, id_b, id_c]).unwrap();
    wait_until("the check ends", || !test.source(id_c).checking);
    assert_eq!(test.source(id_c).new_items.len(), 1);
    assert_eq!(test.source(id_a).new_items.len(), 0);
    assert_eq!(test.source(id_b).new_items.len(), 0);

    // Individual Check Now still works even on a disabled source/site.
    test.reader.lists(&["new_a", "a1"]);
    test.sources.check(id_a).unwrap();
    wait_until("the check ends", || !test.source(id_a).checking);
    assert_eq!(test.source(id_a).new_items.len(), 1);
    // Disabled sources' items don't count in `new_count` or get skipped by `skip_new`.
    assert_eq!(test.sources.new_count(), 1);
    test.sources
        .skip_new(&[ItemKey::of(&video("new_c"))])
        .unwrap();
    assert_eq!(test.source(id_c).new_items.len(), 0);
    assert_eq!(test.source(id_a).new_items.len(), 1);

    // Re-enabling youtube.com restores B while leaving A individually disabled.
    test.sources
        .set_site_disabled("youtube.com", false)
        .unwrap();
    assert!(test.source(id_a).disabled);
    assert!(!test.source(id_b).disabled);
    assert_eq!(test.sources.new_count(), 0);

    // Scheduled checks only queue B (not A which stays individually disabled; C was just checked).
    test.reader.lists(&["new_b", "b1"]);
    test.sources
        .set_options(WatchedSettings {
            schedule: WatchedSchedule::Manual {
                schedule: ManualCheckSchedule::Every { hours: 1 },
            },
            ..WatchedSettings::default()
        })
        .unwrap();
    assert_eq!(test.sources.run_scheduled_due(), 1);
    wait_until("the check ends", || !test.source(id_b).checking);
    assert_eq!(test.source(id_b).new_items.len(), 1);
    assert_eq!(test.sources.new_count(), 1);

    // Turning A back on makes its new item count immediately without losing it.
    test.sources.set_disabled(id_a, false).unwrap();
    assert_eq!(test.sources.new_count(), 2);
}

#[test]
fn per_source_schedule_overrides_work_with_global_off_and_manual_check_all() {
    use crate::settings::{
        AutoCapOverride, ManualCheckSchedule, SourceScheduleOverride, WatchedSchedule,
        WatchedSettings,
    };

    let test = Test::new();
    let now = now_seconds();
    let overridden_manual = test.add_at(
        "https://www.youtube.com/@manual/videos",
        &["m1"],
        FirstItems::FromNow,
    );
    let follow_global = test.add_at(
        "https://www.youtube.com/@global/videos",
        &["g1"],
        FirstItems::FromNow,
    );
    let overridden_off = test.add_at(
        "https://www.instagram.com/manualonly/",
        &["o1"],
        FirstItems::FromNow,
    );

    for id in [overridden_manual, follow_global, overridden_off] {
        test.sources
            .store
            .set_checked(id, now - 30 * 3600, None)
            .unwrap();
    }

    // Global Off + one source overridden to Manual -> schedule_enabled() is true, only that source runs!
    test.sources
        .set_schedule_override(
            overridden_manual,
            Some(SourceScheduleOverride::Manual {
                schedule: ManualCheckSchedule::Every { hours: 1 },
            }),
        )
        .unwrap();
    assert!(test.sources.schedule_enabled());
    assert_eq!(
        test.source(overridden_manual).schedule_info.effective_mode,
        EffectiveScheduleMode::Manual
    );
    assert!(test.source(overridden_manual).schedule_info.overridden);
    assert_eq!(
        test.source(follow_global).schedule_info.effective_mode,
        EffectiveScheduleMode::Off
    );
    test.reader
        .lists_for("https://www.youtube.com/@manual/videos", &["m2", "m1"]);
    assert_eq!(test.sources.run_scheduled_due(), 1);
    wait_until("the check ends", || {
        !test.source(overridden_manual).checking
    });
    assert_eq!(test.source(overridden_manual).new_items.len(), 1);
    assert_eq!(test.source(follow_global).new_items.len(), 0);

    // Global Auto + one source overridden to Off -> scheduler skips `overridden_off`, Check All still checks it!
    test.sources
        .set_schedule_override(overridden_off, Some(SourceScheduleOverride::Off))
        .unwrap();
    test.sources
        .set_schedule_override(
            follow_global,
            Some(SourceScheduleOverride::Auto {
                cap: AutoCapOverride::Hours { hours: 24 },
            }),
        )
        .unwrap();
    test.sources
        .set_options(WatchedSettings {
            schedule: WatchedSchedule::Auto {
                min_hours: 1,
                max_hours: Some(168),
            },
            ..WatchedSettings::default()
        })
        .unwrap();
    test.sources
        .store
        .set_checked(overridden_manual, now - 300, None)
        .unwrap();
    test.reader
        .lists_for("https://www.youtube.com/@global/videos", &["g2", "g1"]);
    test.reader
        .lists_for("https://www.instagram.com/manualonly/", &["o2", "o1"]);
    assert_eq!(test.sources.run_scheduled_due(), 1);
    wait_until("the check ends", || !test.source(follow_global).checking);
    assert_eq!(test.source(follow_global).new_items.len(), 1);
    assert_eq!(test.source(overridden_off).new_items.len(), 0);

    // Manual Check All checks even a source whose automatic timer is Off.
    test.sources.check_many(&[overridden_off]).unwrap();
    wait_until("the check ends", || !test.source(overridden_off).checking);
    assert_eq!(test.source(overridden_off).new_items.len(), 1);
}

#[test]
fn pinning_source_persists_across_reopen_and_survives_disable_toggle() {
    let folder = tempfile::tempdir().unwrap();
    let db_path = folder.path().join("tsundoku.db");
    let settings = Arc::new(SettingsStore::open(folder.path().join("settings.json")).unwrap());
    let downloads = folder.path().join("downloads").display().to_string();
    settings
        .update(|settings| {
            settings.downloads.cookies_browser = None;
            settings.downloads.folder = Some(downloads.clone());
            settings.downloads.at_once = 1;
        })
        .unwrap();
    let reader = Arc::new(FakeReader::default());
    reader.lists(&["p1"]);
    let listener = Arc::new(CountingListener::default());

    let open_sources = || {
        let database = Arc::new(Database::open(&db_path).unwrap());
        let history = Arc::new(
            History::new(Arc::clone(&database), folder.path().join("archive.txt")).unwrap(),
        );
        let presets = Arc::new(PresetManager::new(Arc::clone(&settings)));
        let queue = DownloadQueue::open(QueueServices {
            database: Arc::clone(&database),
            history: Arc::clone(&history),
            tools: Arc::new(ToolManager::new(
                DataPaths::new(folder.path().to_path_buf()),
                Arc::clone(&settings),
                "0.0.0".to_owned(),
            )),
            presets: Arc::clone(&presets),
            settings: Arc::clone(&settings),
            logs_folder: folder.path().join("logs"),
            runner: Arc::new(FailingRunner::default()) as Arc<dyn JobRunner>,
            listener: Arc::new(NoQueueEvents),
            source_choices: Arc::new(WatchedChoices::new(Arc::clone(&database))),
        })
        .unwrap();
        WatchedSources::open(WatchedServices {
            database,
            history,
            queue,
            presets,
            settings: Arc::clone(&settings),
            reader: reader.clone() as Arc<dyn ListingReader>,
            listener: listener.clone(),
            pictures_folder: folder.path().join("pictures"),
        })
    };

    let id = {
        let sources = open_sources();
        let id = sources
            .add(NewWatchedSource {
                url: "https://www.youtube.com/@PinnedArtist".to_owned(),
                kind: ListingKind::Channel,
                name: "Pinned Artist".to_owned(),
                custom_name: None,
                site_name: "youtube.com".to_owned(),
                thumbnail_url: None,
                items: vec![ListedVideo {
                    video: video("p1"),
                    approximate_date: None,
                }],
                first: FirstItems::FromNow,
                folder: None,
                preset_id: None,
                cookie_source: None,
                resolved_cookies: None,
            })
            .unwrap();
        let added = sources
            .list()
            .unwrap()
            .into_iter()
            .find(|s| s.id == id)
            .unwrap();
        assert!(!added.pinned);

        assert_eq!(
            sources.set_pinned(999_999, true),
            Err(WatchedError::NotFound)
        );

        let changes_before = listener.changes.load(Ordering::SeqCst);
        sources.set_pinned(id, true).unwrap();
        let pinned = sources
            .list()
            .unwrap()
            .into_iter()
            .find(|s| s.id == id)
            .unwrap();
        assert!(pinned.pinned);
        assert!(listener.changes.load(Ordering::SeqCst) > changes_before);

        // Disabling keeps pinned = true in SQLite; re-enabling preserves pinned state across reopen too.
        sources.set_disabled(id, true).unwrap();
        let disabled = sources
            .list()
            .unwrap()
            .into_iter()
            .find(|s| s.id == id)
            .unwrap();
        assert!(disabled.disabled);
        assert!(disabled.pinned);
        id
    };

    {
        let reopened = open_sources();
        let persisted = reopened
            .list()
            .unwrap()
            .into_iter()
            .find(|source| source.id == id)
            .unwrap();
        assert!(persisted.disabled);
        assert!(persisted.pinned);

        reopened.set_disabled(id, false).unwrap();
        let reenabled = reopened
            .list()
            .unwrap()
            .into_iter()
            .find(|source| source.id == id)
            .unwrap();
        assert!(!reenabled.disabled);
        assert!(reenabled.pinned);

        reopened.set_pinned(id, false).unwrap();
        let unpinned = reopened
            .list()
            .unwrap()
            .into_iter()
            .find(|source| source.id == id)
            .unwrap();
        assert!(!unpinned.pinned);
    }

    let reopened_again = open_sources();
    let final_state = reopened_again
        .list()
        .unwrap()
        .into_iter()
        .find(|source| source.id == id)
        .unwrap();
    assert!(!final_state.disabled);
    assert!(!final_state.pinned);
}

#[test]
fn allows_watching_same_listing_in_distinct_containers_and_forwards_container_to_queue() {
    let test = Test::new();
    let likes = "https://x.com/i/history/likes";
    let default_id = test
        .sources
        .add(NewWatchedSource {
            url: likes.to_owned(),
            kind: ListingKind::Account,
            name: "X Likes".to_owned(),
            custom_name: None,
            site_name: "x.com".to_owned(),
            thumbnail_url: None,
            items: vec![ListedVideo {
                video: video("main1"),
                approximate_date: None,
            }],
            first: FirstItems::All,
            folder: None,
            preset_id: None,
            cookie_source: None,
            resolved_cookies: None,
        })
        .unwrap();
    let alt_id = test
        .sources
        .add(NewWatchedSource {
            url: likes.to_owned(),
            kind: ListingKind::Account,
            name: "X Likes".to_owned(),
            custom_name: Some("Alt X Likes".to_owned()),
            site_name: "x.com".to_owned(),
            thumbnail_url: None,
            items: vec![ListedVideo {
                video: video("alt1"),
                approximate_date: None,
            }],
            first: FirstItems::All,
            folder: None,
            preset_id: None,
            cookie_source: CookieSource::from_container(Some("firefox-container-6")),
            resolved_cookies: None,
        })
        .unwrap();
    assert_ne!(default_id, alt_id);
    assert_eq!(
        test.source(alt_id).cookie_source,
        CookieSource::from_container(Some("firefox-container-6"))
    );
    let queued = test.queue.items();
    assert_eq!(
        queued
            .iter()
            .find(|item| item.video.video_id == "alt1")
            .and_then(|item| item.cookie_source.as_ref()),
        CookieSource::from_container(Some("firefox-container-6")).as_ref()
    );
    // Changing cookie source via edit_source to an existing (url, cookie_source) conflicts cleanly.
    assert_eq!(
        test.sources
            .edit_source(
                alt_id,
                WatchedEditParams {
                    cookie_source: None,
                    ..WatchedEditParams::default()
                }
            )
            .unwrap_err(),
        WatchedError::AlreadyWatched
    );

    // Same URL can also be watched simultaneously across Zen Profile A container, Zen Profile B container, and Chrome.
    let zen_b = CookieSource::from_parts(
        Some(crate::settings::CookiesBrowser::Zen),
        Some("work"),
        Some("firefox-container-2"),
    )
    .unwrap();
    let chrome_p1 = CookieSource::from_parts(
        Some(crate::settings::CookiesBrowser::Chrome),
        Some("Profile 1"),
        None,
    )
    .unwrap();
    let zen_b_id = test
        .sources
        .add(NewWatchedSource {
            url: likes.to_owned(),
            kind: ListingKind::Account,
            name: "X Likes".to_owned(),
            custom_name: Some("Zen Work".to_owned()),
            site_name: "x.com".to_owned(),
            thumbnail_url: None,
            items: Vec::new(),
            first: FirstItems::FromNow,
            folder: None,
            preset_id: None,
            cookie_source: Some(zen_b.clone()),
            resolved_cookies: None,
        })
        .unwrap();
    let chrome_id = test
        .sources
        .add(NewWatchedSource {
            url: likes.to_owned(),
            kind: ListingKind::Account,
            name: "X Likes".to_owned(),
            custom_name: Some("Chrome".to_owned()),
            site_name: "x.com".to_owned(),
            thumbnail_url: None,
            items: Vec::new(),
            first: FirstItems::FromNow,
            folder: None,
            preset_id: None,
            cookie_source: Some(chrome_p1.clone()),
            resolved_cookies: None,
        })
        .unwrap();
    assert_eq!(test.source(zen_b_id).cookie_source, Some(zen_b.clone()));
    assert_eq!(test.source(chrome_id).cookie_source, Some(chrome_p1));
    assert_eq!(
        test.sources.set_cookie_source(chrome_id, None).unwrap_err(),
        WatchedError::AlreadyWatched
    );
    let updated_chrome = CookieSource::from_parts(
        Some(crate::settings::CookiesBrowser::Chrome),
        Some("Profile 2"),
        None,
    )
    .unwrap();
    test.sources
        .set_cookie_source(chrome_id, Some(updated_chrome.clone()))
        .unwrap();
    assert_eq!(test.source(chrome_id).cookie_source, Some(updated_chrome));
    assert_eq!(test.source(chrome_id).resolved_cookies, None);

    // A check persists Listing::resolved_cookies onto the watched source.
    let expected_attribution = crate::browsers::CookieAttribution {
        source: zen_b,
        profile_name: "Work".to_owned(),
        container_name: Some("R-18".to_owned()),
        container_color: Some("pink".to_owned()),
    };
    *lock(&test.reader.resolved_cookies) = Some(expected_attribution.clone());
    test.reader.lists_for(likes, &["fresh1"]);
    test.check(zen_b_id);
    assert_eq!(
        test.source(zen_b_id).resolved_cookies,
        Some(expected_attribution)
    );
}

#[test]
fn previews_watched_folder_for_saved_source_cycling_unlocked_first_and_seen_items() {
    use crate::metadata::{FanboxDetails, PostContents};

    let test = Test::new();
    let downloads = test.settings.get().downloads.resolved_folder();
    let x_post = |id: &str, handle: &str, nick: &str, locked: bool| VideoInfo {
        site: "twitter".to_owned(),
        site_name: "x.com".to_owned(),
        video_id: id.to_owned(),
        url: format!("https://x.com/{handle}/status/{id}"),
        title: format!("Post {id}"),
        uploader: Some(nick.to_owned()),
        account: Some(handle.to_owned()),
        duration_seconds: None,
        upload_date: Some("2026-12-10".to_owned()),
        thumbnail_url: None,
        best_height: None,
        post: Some(PostContents {
            images: 1,
            videos: 0,
            others: 0,
        }),
        files: None,
        post_files: Vec::new(),
        shared_files: Vec::new(),
        playlist: Some("@me Likes".to_owned()),
        tags: Vec::new(),
        pixiv: None,
        fanbox: locked.then_some(FanboxDetails {
            fee: 500,
            locked: true,
        }),
        links: Vec::new(),
        trackers: Vec::new(),
        direct: None,
        checksum: None,
    };

    // Added with FromNow so unlocked items stay `Seen` (0 new/skipped items), and `charlie` marked `Locked` first
    // in listing order to confirm unlocked items are preferred ahead of locked ones.
    let id = test
        .sources
        .add(NewWatchedSource {
            url: "https://x.com/me/likes".to_owned(),
            kind: ListingKind::Account,
            name: "@me Likes".to_owned(),
            custom_name: None,
            site_name: "x.com".to_owned(),
            thumbnail_url: None,
            items: vec![
                ListedVideo {
                    video: x_post("3", "charlie", "Charlie", true),
                    approximate_date: None,
                },
                ListedVideo {
                    video: x_post("1", "alice", "Alice", false),
                    approximate_date: None,
                },
                ListedVideo {
                    video: x_post("2", "bob", "Bob", false),
                    approximate_date: None,
                },
            ],
            first: FirstItems::FromNow,
            folder: None,
            preset_id: None,
            cookie_source: None,
            resolved_cookies: None,
        })
        .unwrap();
    test.sources
        .store
        .set_state(
            id,
            &[ItemKey::of(&x_post("3", "charlie", "Charlie", true))],
            ItemState::Locked,
        )
        .unwrap();

    // Wait-free SQLite lookup prefers unlocked items first and wraps modulo total item count.
    let first = test
        .sources
        .preview_folder(WatchedFolderPreviewRequest {
            source_id: Some(id),
            sample_index: 0,
            folder: Some("X Likes\\{account}".to_owned()),
            preset_id: Some("audio-mp3".to_owned()),
            ..WatchedFolderPreviewRequest::default()
        })
        .unwrap()
        .expect("seen items should still produce a preview");
    assert_eq!(
        first.destination.folder,
        downloads.join("X Likes\\alice").display().to_string()
    );
    assert_eq!(first.destination.source, DestinationSource::Chosen);
    assert_eq!(first.sample_title, "Post 1");
    assert_eq!(first.sample_uploader.as_deref(), Some("Alice"));
    assert_eq!(first.sample_account.as_deref(), Some("alice"));
    assert_eq!((first.sample_index, first.sample_count), (0, 3));

    let second = test
        .sources
        .preview_folder(WatchedFolderPreviewRequest {
            source_id: Some(id),
            sample_index: 1,
            folder: Some("X Likes\\{account}".to_owned()),
            ..WatchedFolderPreviewRequest::default()
        })
        .unwrap()
        .unwrap();
    assert_eq!(
        second.destination.folder,
        downloads.join("X Likes\\bob").display().to_string()
    );
    assert_eq!((second.sample_index, second.sample_count), (1, 3));

    let wrapped = test
        .sources
        .preview_folder(WatchedFolderPreviewRequest {
            source_id: Some(id),
            sample_index: 5,
            folder: Some("X Likes\\{account}".to_owned()),
            ..WatchedFolderPreviewRequest::default()
        })
        .unwrap()
        .unwrap();
    assert_eq!(
        wrapped.destination.folder,
        downloads.join("X Likes\\charlie").display().to_string()
    );
    assert_eq!((wrapped.sample_index, wrapped.sample_count), (2, 3));

    // Empty / whitespace Save In previews the Rules decision.
    let by_rules = test
        .sources
        .preview_folder(WatchedFolderPreviewRequest {
            source_id: Some(id),
            sample_index: 0,
            folder: Some("   ".to_owned()),
            ..WatchedFolderPreviewRequest::default()
        })
        .unwrap()
        .unwrap();
    assert_eq!(
        by_rules.destination.folder,
        downloads.join("X").display().to_string()
    );
    assert_eq!(
        by_rules.destination.source,
        DestinationSource::Rule { number: 1 }
    );
}

#[test]
fn previews_watched_folder_for_unsaved_listing_presets_and_empty_sources() {
    use crate::metadata::{PixivDetails, PixivWorkType, PostContents};

    let test = Test::new();
    let downloads = test.settings.get().downloads.resolved_folder();

    // 0-item source and missing source both return None.
    let empty_id = test.add(&[], FirstItems::FromNow);
    assert_eq!(
        test.sources
            .preview_folder(WatchedFolderPreviewRequest {
                source_id: Some(empty_id),
                folder: Some("{site}".to_owned()),
                ..WatchedFolderPreviewRequest::default()
            })
            .unwrap(),
        None
    );
    assert_eq!(
        test.sources
            .preview_folder(WatchedFolderPreviewRequest {
                source_id: Some(99_999),
                folder: Some("{site}".to_owned()),
                ..WatchedFolderPreviewRequest::default()
            })
            .unwrap(),
        None
    );

    // Explicit `sample_video` (WatchForm) uses the selected preset for videos (`{preset}`).
    let audio_preset = PresetManager::new(Arc::clone(&test.settings))
        .overview()
        .presets
        .into_iter()
        .find(|preset| preset.is_audio())
        .expect("built-in audio preset");
    let channel_video = VideoInfo {
        playlist: Some("Someone".to_owned()),
        ..video("v1")
    };
    let with_preset = test
        .sources
        .preview_folder(WatchedFolderPreviewRequest {
            sample_video: Some(channel_video.clone()),
            folder: Some("{playlist}\\{preset}".to_owned()),
            preset_id: Some(audio_preset.id.clone()),
            ..WatchedFolderPreviewRequest::default()
        })
        .unwrap()
        .unwrap();
    assert_eq!(
        with_preset.destination.folder,
        downloads
            .join(format!("Someone\\{}", audio_preset.name))
            .display()
            .to_string()
    );
    assert_eq!(with_preset.destination.source, DestinationSource::Chosen);

    // Empty Save In on WatchForm previews the catch-all rule (`YouTube`).
    let rules_fallback = test
        .sources
        .preview_folder(WatchedFolderPreviewRequest {
            sample_video: Some(channel_video),
            folder: None,
            preset_id: None,
            ..WatchedFolderPreviewRequest::default()
        })
        .unwrap()
        .unwrap();
    assert_eq!(
        rules_fallback.destination.folder,
        downloads.join("YouTube").display().to_string()
    );
    assert_eq!(
        rules_fallback.destination.source,
        DestinationSource::Rule { number: 1 }
    );

    // Pixiv placeholders resolve cleanly when previewing a Pixiv listing post.
    let pixiv_post = VideoInfo {
        site: "pixiv".to_owned(),
        site_name: "pixiv.net".to_owned(),
        video_id: "12345".to_owned(),
        url: "https://www.pixiv.net/artworks/12345".to_owned(),
        title: "Artwork".to_owned(),
        uploader: Some("Artist".to_owned()),
        account: Some("artist_id".to_owned()),
        post: Some(PostContents {
            images: 2,
            videos: 0,
            others: 0,
        }),
        pixiv: Some(PixivDetails {
            rating: Some("General".to_owned()),
            work_type: Some(PixivWorkType::Illustration),
            ai: true,
            series: Some("My Series".to_owned()),
        }),
        ..video("12345")
    };
    let pixiv_preview = test
        .sources
        .preview_folder(WatchedFolderPreviewRequest {
            sample_video: Some(pixiv_post),
            folder: Some("Pixiv\\{account}\\{series} {ai}".to_owned()),
            preset_id: Some(audio_preset.id),
            ..WatchedFolderPreviewRequest::default()
        })
        .unwrap()
        .unwrap();
    assert_eq!(
        pixiv_preview.destination.folder,
        downloads
            .join("Pixiv\\artist_id\\My Series AI")
            .display()
            .to_string()
    );
}

#[test]
fn add_with_queued_reports_exact_queued_keys_across_first_items() {
    let test = Test::new();

    // Seed one downloaded item and one already-queued item so Latest / All / Picked skip them accurately.
    test.downloaded("downloaded");
    test.queue
        .add_many(
            vec![QueuePick {
                video: video("already-queued"),
                preset_id: Some("best-video".to_owned()),
                overwrite: false,
                folder: None,
                quality: None,
                clip_range: None,
                exact_cut: false,
            }],
            None,
        )
        .unwrap();

    let locked = VideoInfo {
        fanbox: Some(crate::metadata::FanboxDetails {
            fee: 500,
            locked: true,
        }),
        ..video("locked")
    };
    let listed = |ids: &[&str]| {
        ids.iter()
            .map(|id| ListedVideo {
                video: video(id),
                approximate_date: None,
            })
            .collect::<Vec<_>>()
    };

    // 1. FromNow queues nothing.
    let from_now = test
        .sources
        .add_with_queued(NewWatchedSource {
            url: "https://www.youtube.com/@fromnow/videos".to_owned(),
            kind: ListingKind::Channel,
            name: "From Now".to_owned(),
            custom_name: None,
            site_name: "youtube.com".to_owned(),
            thumbnail_url: None,
            items: listed(&["fn-1", "fn-2"]),
            first: FirstItems::FromNow,
            folder: None,
            preset_id: None,
            cookie_source: None,
            resolved_cookies: None,
        })
        .unwrap();
    assert!(from_now.queued.is_empty());

    // 2. Latest excludes downloaded, queued, and locked items, reporting only newly queued keys.
    let latest = test
        .sources
        .add_with_queued(NewWatchedSource {
            url: "https://www.youtube.com/@latest/videos".to_owned(),
            kind: ListingKind::Channel,
            name: "Latest".to_owned(),
            custom_name: None,
            site_name: "youtube.com".to_owned(),
            thumbnail_url: None,
            items: vec![
                ListedVideo {
                    video: video("latest-1"),
                    approximate_date: None,
                },
                ListedVideo {
                    video: locked.clone(),
                    approximate_date: None,
                },
                ListedVideo {
                    video: video("already-queued"),
                    approximate_date: None,
                },
                ListedVideo {
                    video: video("latest-2"),
                    approximate_date: None,
                },
            ],
            first: FirstItems::Latest { count: 3 },
            folder: None,
            preset_id: None,
            cookie_source: None,
            resolved_cookies: None,
        })
        .unwrap();
    assert_eq!(latest.queued, vec![key("latest-1")]);

    // 3. Picked excludes already-queued items even if included in the selection list.
    let picked = test
        .sources
        .add_with_queued(NewWatchedSource {
            url: "https://www.youtube.com/@picked/videos".to_owned(),
            kind: ListingKind::Channel,
            name: "Picked".to_owned(),
            custom_name: None,
            site_name: "youtube.com".to_owned(),
            thumbnail_url: None,
            items: listed(&["picked-1", "already-queued", "picked-2"]),
            first: FirstItems::Picked {
                items: vec![key("picked-1"), key("already-queued")],
            },
            folder: None,
            preset_id: None,
            cookie_source: None,
            resolved_cookies: None,
        })
        .unwrap();
    assert_eq!(picked.queued, vec![key("picked-1")]);

    // 4. All excludes downloaded, already-queued, and locked items.
    let all = test
        .sources
        .add_with_queued(NewWatchedSource {
            url: "https://www.youtube.com/@all/videos".to_owned(),
            kind: ListingKind::Channel,
            name: "All".to_owned(),
            custom_name: None,
            site_name: "youtube.com".to_owned(),
            thumbnail_url: None,
            items: vec![
                ListedVideo {
                    video: video("downloaded"),
                    approximate_date: None,
                },
                ListedVideo {
                    video: locked,
                    approximate_date: None,
                },
                ListedVideo {
                    video: video("all-1"),
                    approximate_date: None,
                },
                ListedVideo {
                    video: video("all-2"),
                    approximate_date: None,
                },
            ],
            first: FirstItems::All,
            folder: None,
            preset_id: None,
            cookie_source: None,
            resolved_cookies: None,
        })
        .unwrap();
    assert_eq!(all.queued, vec![key("all-1"), key("all-2")]);
}

#[test]
fn picker_downloads_inherit_watched_save_in_and_preset_with_container_isolation() {
    use crate::packages::PackageStore;
    use crate::rules::FolderRule;

    let test = Test::new();
    let downloads = test.settings.get().downloads.resolved_folder();
    let presets = PresetManager::new(Arc::clone(&test.settings)).overview();
    let audio_preset = presets
        .presets
        .iter()
        .find(|preset| preset.is_audio())
        .expect("built-in audio preset")
        .clone();
    let default_preset = presets
        .presets
        .iter()
        .find(|preset| preset.id == presets.default_id)
        .expect("default preset")
        .clone();

    // Catch-all folder rule that would put downloads into `<downloads>/RulesFolder` unless Save In overrides it.
    test.settings
        .update(|settings| {
            settings.rules.list.push(FolderRule {
                id: "catch-all".to_owned(),
                folder: "RulesFolder".to_owned(),
                ..crate::rules::catch_all_rule()
            });
        })
        .unwrap();

    // Watch CHANNEL in container 2 with Save In + Videos Start As, and watch the same URL without a container using Rules.
    test.sources
        .add_with_queued(NewWatchedSource {
            url: CHANNEL.to_owned(),
            kind: ListingKind::Channel,
            name: "Someone".to_owned(),
            custom_name: None,
            site_name: "youtube.com".to_owned(),
            thumbnail_url: None,
            items: Vec::new(),
            first: FirstItems::FromNow,
            folder: Some("Watched\\{uploader}\\{preset}".to_owned()),
            preset_id: Some(audio_preset.id.clone()),
            cookie_source: CookieSource::from_container(Some("firefox-container-2")),
            resolved_cookies: None,
        })
        .unwrap();
    test.sources
        .add_with_queued(NewWatchedSource {
            url: CHANNEL.to_owned(),
            kind: ListingKind::Channel,
            name: "Someone".to_owned(),
            custom_name: None,
            site_name: "youtube.com".to_owned(),
            thumbnail_url: None,
            items: Vec::new(),
            first: FirstItems::FromNow,
            folder: None,
            preset_id: None,
            cookie_source: None,
            resolved_cookies: None,
        })
        .unwrap();

    let source_for = |container: Option<&str>| QueueSource {
        url: CHANNEL.to_owned(),
        kind: ListingKind::Channel,
        name: "Someone".to_owned(),
        site_name: "youtube.com".to_owned(),
        thumbnail_url: None,
        cookie_source: CookieSource::from_container(container),
    };

    // 1. Container 2 download with no explicit preset/folder inherits watched Save In and Videos Start As.
    test.queue
        .add_many_with(
            vec![QueuePick {
                video: video("inherited"),
                preset_id: None,
                overwrite: false,
                folder: None,
                quality: None,
                clip_range: None,
                exact_cut: false,
            }],
            Some(source_for(Some("firefox-container-02"))),
            None,
        )
        .unwrap();
    let inherited = test
        .queue
        .items()
        .into_iter()
        .find(|item| item.video.video_id == "inherited")
        .unwrap();
    assert_eq!(
        inherited.preset.as_ref().map(|preset| preset.id.as_str()),
        Some(audio_preset.id.as_str())
    );
    assert_eq!(
        inherited.folder,
        downloads
            .join(format!("Watched\\Someone\\{}", audio_preset.name))
            .display()
            .to_string()
    );
    assert!(inherited.folder_chosen);

    // 2. Explicit picker preset overrides Videos Start As and updates `{preset}` in watched Save In.
    test.queue
        .add_many_with(
            vec![QueuePick {
                video: video("override-preset"),
                preset_id: Some(default_preset.id.clone()),
                overwrite: false,
                folder: None,
                quality: None,
                clip_range: None,
                exact_cut: false,
            }],
            Some(source_for(Some("firefox-container-2"))),
            None,
        )
        .unwrap();
    let overridden = test
        .queue
        .items()
        .into_iter()
        .find(|item| item.video.video_id == "override-preset")
        .unwrap();
    assert_eq!(
        overridden.preset.as_ref().map(|preset| preset.id.as_str()),
        Some(default_preset.id.as_str())
    );
    assert_eq!(
        overridden.folder,
        downloads
            .join(format!("Watched\\Someone\\{}", default_preset.name))
            .display()
            .to_string()
    );

    // 3. Same URL without container falls back cleanly to RulesFolder (isolated from container 2).
    test.queue
        .add_many_with(
            vec![QueuePick {
                video: video("uncontainered"),
                preset_id: Some(default_preset.id.clone()),
                overwrite: false,
                folder: None,
                quality: None,
                clip_range: None,
                exact_cut: false,
            }],
            Some(source_for(None)),
            None,
        )
        .unwrap();
    let uncontainered = test
        .queue
        .items()
        .into_iter()
        .find(|item| item.video.video_id == "uncontainered")
        .unwrap();
    assert_eq!(
        uncontainered.folder,
        downloads.join("RulesFolder").display().to_string()
    );

    // 4. Explicit package selection overrides watched Save In.
    let packages = PackageStore::new(Arc::clone(&test.database), Arc::clone(&test.settings));
    let package = packages
        .create_or_resurrect("Batch Pack", &downloads.display().to_string(), true, None)
        .unwrap();
    test.queue
        .add_many_with(
            vec![QueuePick {
                video: video("packaged"),
                preset_id: Some(default_preset.id),
                overwrite: false,
                folder: None,
                quality: None,
                clip_range: None,
                exact_cut: false,
            }],
            Some(source_for(Some("firefox-container-2"))),
            Some(package.id),
        )
        .unwrap();
    let packaged = test
        .queue
        .items()
        .into_iter()
        .find(|item| item.video.video_id == "packaged")
        .unwrap();
    assert_eq!(packaged.package_id, Some(package.id));
    assert_eq!(packaged.folder, package.folder);
}

#[test]
fn ask_every_time_watched_source_keeps_new_and_downloads_with_quality_selection() {
    let test = Test::new();
    let added = test
        .sources
        .add_with_queued(NewWatchedSource {
            url: CHANNEL.to_owned(),
            kind: ListingKind::Channel,
            name: "Someone".to_owned(),
            custom_name: None,
            site_name: "youtube.com".to_owned(),
            thumbnail_url: None,
            items: ["ask1", "ask2"]
                .into_iter()
                .map(|id| ListedVideo {
                    video: video(id),
                    approximate_date: None,
                })
                .collect(),
            first: FirstItems::All,
            folder: None,
            preset_id: Some(crate::presets::ASK_PRESET_ID.to_owned()),
            cookie_source: None,
            resolved_cookies: None,
        })
        .unwrap();
    assert!(added.queued.is_empty());
    assert!(test.queue.items().is_empty());
    let source = test.source(added.id);
    assert_eq!(source.new_items.len(), 2);

    let quality = crate::formats::QualitySelection {
        mode: crate::formats::QualityMode::Video,
        format_selector: "313+251".to_owned(),
        container: Some(crate::presets::VideoContainer::Mkv),
        audio_format: None,
        height: Some(2160),
        summary: "2160p MKV".to_owned(),
        embed_subtitles: false,
        subtitle_languages: "en.*".to_owned(),
        clip_range: None,
        exact_cut: false,
    };
    let queued = test
        .sources
        .download_with_qualities(
            added.id,
            &[ItemKey {
                site: "youtube".to_owned(),
                video_id: "ask1".to_owned(),
            }],
            &[],
            &[crate::formats::ItemQuality {
                site: "youtube".to_owned(),
                video_id: "ask1".to_owned(),
                quality,
            }],
        )
        .unwrap();
    assert_eq!(queued, 1);
    let items = test.queue.items();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].video.video_id, "ask1");
    let args = items[0].preset.as_ref().unwrap().to_args().unwrap();
    assert_eq!(&args[..2], ["-f", "313+251"]);
}

#[test]
fn a_quiet_source_goes_dormant_and_wakes_by_a_find_or_by_hand() {
    use crate::settings::{
        ManualCheckSchedule, SourceScheduleOverride, WatchedSchedule, WatchedSettings,
    };
    const DAY: i64 = 86_400;
    let now = super::now_seconds();
    let test = Test::new();
    let id = test.add(&["b", "a"], FirstItems::FromNow);
    let store = &test.sources.store;
    let dormant_with = |schedule_override: Option<SourceScheduleOverride>| {
        store.set_schedule_override(id, schedule_override).unwrap();
        test.source(id).dormant
    };
    test.sources
        .set_options(WatchedSettings {
            schedule: WatchedSchedule::Manual {
                schedule: ManualCheckSchedule::Every { hours: 1 },
            },
            ..WatchedSettings::default()
        })
        .unwrap();
    store.set_found(id, now - 200 * DAY).unwrap();
    test.database
        .lock()
        .execute(
            "UPDATE watched_sources SET added_at = ?1",
            [now - 300 * DAY],
        )
        .unwrap();

    // The last check that worked was before the 180 days were over, and one that fails since changes nothing.
    store.set_checked(id, now - 100 * DAY, None).unwrap();
    store
        .set_checked(id, now - DAY, Some(&PreviewError::UnsupportedSite))
        .unwrap();
    assert!(!test.source(id).dormant);

    store.set_checked(id, now - DAY, None).unwrap();
    let quiet = test.source(id);
    assert!(quiet.dormant);
    assert_eq!(quiet.quiet_since, now - 200 * DAY);
    assert_eq!(quiet.schedule_info.next_check_at, None);
    assert_eq!(test.sources.run_scheduled_due(), 0);
    // It stays dormant when a check fails, and never is one with its own schedule.
    store
        .set_checked(id, now - DAY, Some(&PreviewError::UnsupportedSite))
        .unwrap();
    assert!(test.source(id).dormant);
    assert!(!dormant_with(Some(SourceScheduleOverride::Off)));
    assert!(dormant_with(None));

    // Check Now on it still works, and what it finds wakes it.
    test.reader.lists(&["b", "a"]);
    test.check(id);
    assert!(test.source(id).dormant);
    test.reader.lists(&["c", "b", "a"]);
    test.check(id);
    assert_eq!(test.new_ids(id), ["c"]);
    assert!(!test.source(id).dormant);

    store.set_found(id, now - 200 * DAY).unwrap();
    assert!(test.source(id).dormant);
    test.sources.wake_up(id).unwrap();
    assert!(!test.source(id).dormant);
    assert!(test.source(id).schedule_info.next_check_at.is_some());
}

#[test]
fn filters_pixiv_banned_tags_on_check_follow_and_apply() {
    use crate::metadata::VideoTag;

    let pixiv_item = |id: &str, tags: Vec<VideoTag>| VideoInfo {
        site: "pixiv".to_owned(),
        site_name: "pixiv.net".to_owned(),
        video_id: id.to_owned(),
        url: format!("https://www.pixiv.net/artworks/{id}"),
        title: format!("Art {id}"),
        tags,
        ..video(id)
    };
    let test = Test::new();
    test.settings
        .update(|settings| {
            settings.downloads.pixiv_banned_tags = vec!["R-18G".to_owned(), "AI*".to_owned()];
        })
        .unwrap();

    // Follow with Latest skips banned items (marking them Seen) without queuing them.
    let latest_id = test
        .sources
        .add_with_queued(NewWatchedSource {
            url: "https://www.pixiv.net/users/100".to_owned(),
            kind: ListingKind::Account,
            name: "Artist".to_owned(),
            custom_name: None,
            site_name: "pixiv.net".to_owned(),
            thumbnail_url: None,
            items: vec![
                ListedVideo {
                    video: pixiv_item("keep-1", vec![VideoTag::named("R-18")]),
                    approximate_date: None,
                },
                ListedVideo {
                    video: pixiv_item("ban-1", vec![VideoTag::named("R-18G")]),
                    approximate_date: None,
                },
            ],
            first: FirstItems::Latest { count: 2 },
            folder: None,
            preset_id: None,
            cookie_source: None,
            resolved_cookies: None,
        })
        .unwrap();
    assert_eq!(
        latest_id.queued,
        vec![ItemKey {
            site: "pixiv".to_owned(),
            video_id: "keep-1".to_owned()
        }]
    );

    // Follow with Picked still downloads an explicitly ticked banned-tag item.
    let picked = test
        .sources
        .add_with_queued(NewWatchedSource {
            url: "https://www.pixiv.net/users/101".to_owned(),
            kind: ListingKind::Account,
            name: "Artist 2".to_owned(),
            custom_name: None,
            site_name: "pixiv.net".to_owned(),
            thumbnail_url: None,
            items: vec![ListedVideo {
                video: pixiv_item("ban-picked", vec![VideoTag::named("R-18G")]),
                approximate_date: None,
            }],
            first: FirstItems::Picked {
                items: vec![ItemKey {
                    site: "pixiv".to_owned(),
                    video_id: "ban-picked".to_owned(),
                }],
            },
            folder: None,
            preset_id: None,
            cookie_source: None,
            resolved_cookies: None,
        })
        .unwrap();
    assert_eq!(picked.queued.len(), 1);

    // Checks drop matching Pixiv items silently as Seen while keeping non-banned ones and non-Pixiv items.
    let found = Listing {
        kind: ListingKind::Account,
        title: "Artist".to_owned(),
        uploader: None,
        site_name: "pixiv.net".to_owned(),
        url: "https://www.pixiv.net/users/100".to_owned(),
        thumbnail_url: None,
        total: None,
        media_total: None,
        pace: None,
        newest_only: true,
        items: vec![
            ListedItem {
                video: pixiv_item(
                    "new-keep",
                    vec![VideoTag {
                        name: "原神".to_owned(),
                        english: Some("Genshin Impact".to_owned()),
                    }],
                ),
                approximate_date: None,
                last_download: None,
                in_queue: false,
            },
            ListedItem {
                video: pixiv_item("new-ban-ai", vec![VideoTag::named("AI生成")]),
                approximate_date: None,
                last_download: None,
                in_queue: false,
            },
            ListedItem {
                video: pixiv_item("keep-1", vec![]),
                approximate_date: None,
                last_download: None,
                in_queue: false,
            },
        ],
        more: None,
        also_read: Vec::new(),
        resolved_cookies: None,
    };
    let stored = test.sources.store.source(latest_id.id).unwrap().unwrap();
    let known = test.sources.known_items(latest_id.id).unwrap();
    let count = test
        .sources
        .keep_new(&stored, &found, &known, |item| {
            test.sources.is_known(&known, item)
        })
        .unwrap();
    assert_eq!(count, 1);
    let source = test.source(latest_id.id);
    assert_eq!(
        source
            .new_items
            .iter()
            .map(|item| item.video.video_id.as_str())
            .collect::<Vec<_>>(),
        vec!["new-keep"]
    );
    let ban_state = test
        .sources
        .store
        .items(latest_id.id)
        .unwrap()
        .into_iter()
        .find(|item| item.video.video_id == "new-ban-ai")
        .unwrap()
        .state;
    assert_eq!(ban_state, ItemState::Seen);

    // Non-Pixiv items with the same tag stay untouched, and adding a tag clears matching New Pixiv items.
    let yt_id = test.add_at("https://www.youtube.com/@other", &[], FirstItems::FromNow);
    test.settings
        .update(|settings| {
            settings
                .downloads
                .pixiv_banned_tags
                .push("genshin impact".to_owned());
        })
        .unwrap();
    let cleared = test.sources.apply_pixiv_banned_tags().unwrap();
    assert_eq!(cleared, 1);
    assert!(test.source(latest_id.id).new_items.is_empty());
    assert!(test.source(yt_id).new_items.is_empty());
}
