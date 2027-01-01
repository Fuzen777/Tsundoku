//! The pending links, read by a fake reader the tests answer for, and started into a queue whose downloads fail at
//! once, so what was added stays in it to look at.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::data_folder::DataPaths;
use crate::downloads::{
    DownloadProgress, JobOutcome, JobRunner, JobSpec, QueueItem, QueueListener, QueueServices,
};
use crate::history::NewDownload;
use crate::listing::ListedItem;
use crate::metadata::{FileContents, PostContents, SignInCookies};
use crate::passwords::Password;
use crate::rules::DownloadKind;
use crate::settings::{
    ClipboardShortcut, DesktopNotificationMode, NotificationCorner, PauseRange, SitePace,
    SitePacing,
};
use crate::test_wait::wait_until;
use crate::tools::ToolManager;

/// Answers what each link is: a YouTube video, an Instagram post or a MEGA folder named after the link's end, unless
/// a test gave another answer. A held link isn't answered until it's let go, or its read is cancelled.
#[derive(Default)]
struct FakeReader {
    /// Each link read, when, and whether yt-dlp could look at any page.
    reads: Mutex<Vec<(String, Instant, bool)>>,
    answers: Mutex<HashMap<String, Result<Fetched, PreviewError>>>,
    held: Mutex<HashSet<String>>,
    /// Links that only open with a password, and the password.
    locked: Mutex<HashMap<String, String>>,
    /// The password each read was given, in order.
    passwords: Mutex<Vec<(String, Option<String>)>>,
    /// Answers for background profile pre-fetches (`read_listing`).
    listings: Mutex<HashMap<String, Result<Listing, PreviewError>>>,
    listing_reads: Mutex<Vec<String>>,
    /// Batches returned by `read_more`, keyed by `more.link`.
    more_batches: Mutex<HashMap<String, Vec<crate::listing::MoreItems>>>,
    /// Optional error returned after `more_batches` are emitted.
    more_errors: Mutex<HashMap<String, PreviewError>>,
    /// Held `more.link` URLs wait until released or cancelled.
    held_more: Mutex<HashSet<String>>,
    /// Links currently running inside `read_more`, to verify serialization and parallelism.
    active_more: Mutex<HashSet<String>>,
    /// Observed max concurrent `read_more` calls across all links.
    max_concurrent_more: AtomicUsize,
    /// Every `more.link` that entered `read_more`, in order.
    more_reads: Mutex<Vec<String>>,
}

impl FakeReader {
    fn answer(&self, link: &str, answer: Result<Fetched, PreviewError>) {
        lock(&self.answers).insert(link.to_owned(), answer);
    }

    fn answer_listing(&self, link: &str, answer: Result<Listing, PreviewError>) {
        lock(&self.listings).insert(link.to_owned(), answer);
    }

    fn listing_reads(&self) -> Vec<String> {
        lock(&self.listing_reads).clone()
    }

    fn answer_more(
        &self,
        link: &str,
        batches: Vec<crate::listing::MoreItems>,
        error: Option<PreviewError>,
    ) {
        lock(&self.more_batches).insert(link.to_owned(), batches);
        if let Some(error) = error {
            lock(&self.more_errors).insert(link.to_owned(), error);
        } else {
            lock(&self.more_errors).remove(link);
        }
    }

    fn hold_more(&self, link: &str) {
        lock(&self.held_more).insert(link.to_owned());
    }

    fn release_more(&self, link: &str) {
        lock(&self.held_more).remove(link);
    }

    fn more_reads(&self) -> Vec<String> {
        lock(&self.more_reads).clone()
    }

    fn active_more_count(&self) -> usize {
        lock(&self.active_more).len()
    }

    fn max_concurrent_more(&self) -> usize {
        self.max_concurrent_more.load(Ordering::SeqCst)
    }

    fn hold(&self, link: &str) {
        lock(&self.held).insert(link.to_owned());
    }

    /// The link needs `password`, as a file host's or a video's that takes one.
    fn lock_with(&self, link: &str, password: &str) {
        lock(&self.locked).insert(link.to_owned(), password.to_owned());
    }

    fn passwords_given(&self, link: &str) -> Vec<Option<String>> {
        lock(&self.passwords)
            .iter()
            .filter(|(read, _)| read == link)
            .map(|(_, password)| password.clone())
            .collect()
    }

    fn release(&self, link: &str) {
        lock(&self.held).remove(link);
    }

    fn reads(&self) -> Vec<String> {
        lock(&self.reads)
            .iter()
            .map(|(link, _, _)| link.clone())
            .collect()
    }

    fn read_at(&self, link: &str) -> Instant {
        lock(&self.reads)
            .iter()
            .find(|(read, _, _)| read == link)
            .map(|(_, at, _)| *at)
            .unwrap()
    }

    fn read_any_page(&self, link: &str) -> bool {
        lock(&self.reads)
            .iter()
            .find(|(read, _, _)| read == link)
            .map(|(_, _, any_page)| *any_page)
            .unwrap()
    }
}

impl LinkReader for FakeReader {
    fn read(
        &self,
        link: &str,
        any_page: bool,
        password: Option<&Password>,
        _cookie_source: Option<&crate::browsers::CookieSource>,
        _rule_id: Option<&str>,
        cancel: &CancelToken,
    ) -> Result<Fetched, PreviewError> {
        lock(&self.reads).push((link.to_owned(), Instant::now(), any_page));
        lock(&self.passwords).push((
            link.to_owned(),
            password.map(|password| password.reveal().to_owned()),
        ));
        while lock(&self.held).contains(link) {
            if cancel.is_cancelled() {
                return Err(PreviewError::Cancelled);
            }
            thread::sleep(Duration::from_millis(5));
        }
        if let Some(needed) = lock(&self.locked).get(link) {
            match password {
                Some(given) if given.reveal() == needed => {}
                given => {
                    return Err(PreviewError::password_needed(given.is_some()));
                }
            }
        }
        lock(&self.answers)
            .get(link)
            .cloned()
            .unwrap_or_else(|| Ok(fetched(video_at(link))))
    }

    fn read_listing(
        &self,
        link: &str,
        _cookie_source: Option<&crate::browsers::CookieSource>,
        _rule_id: Option<&str>,
        cancel: &CancelToken,
    ) -> Result<Listing, PreviewError> {
        lock(&self.listing_reads).push(link.to_owned());
        while lock(&self.held).contains(link) {
            if cancel.is_cancelled() {
                return Err(PreviewError::Cancelled);
            }
            thread::sleep(Duration::from_millis(5));
        }
        lock(&self.listings)
            .get(link)
            .cloned()
            .unwrap_or_else(|| Ok(sample_listing(link)))
    }

    fn read_more(
        &self,
        more: &crate::listing::ListingMore,
        _read: crate::listing::MoreRead,
        _rule_id: Option<&str>,
        cancel: &CancelToken,
        on_batch: &mut dyn FnMut(crate::listing::MoreItems) -> Result<u32, PreviewError>,
        _on_pause: &(dyn Fn(Option<i64>) + Sync),
        on_progress: &(dyn Fn(crate::listing::ListingProgress) + Sync),
    ) -> Result<(), PreviewError> {
        let link = more.link.clone();
        lock(&self.more_reads).push(link.clone());
        let current = {
            let mut active = lock(&self.active_more);
            active.insert(link.clone());
            active.len()
        };
        self.max_concurrent_more
            .fetch_max(current, Ordering::SeqCst);
        let result = (|| {
            on_progress(crate::listing::ListingProgress::Connecting);
            while lock(&self.held_more).contains(&link) {
                if cancel.is_cancelled() {
                    return Err(PreviewError::Cancelled);
                }
                thread::sleep(Duration::from_millis(5));
            }
            let batches = lock(&self.more_batches).remove(&link).unwrap_or_default();
            for batch in batches {
                if cancel.is_cancelled() {
                    return Err(PreviewError::Cancelled);
                }
                on_batch(batch)?;
            }
            if let Some(error) = lock(&self.more_errors).remove(&link) {
                return Err(error);
            }
            Ok(())
        })();
        lock(&self.active_more).remove(&link);
        result
    }
}

/// Every download fails at once, so the queue keeps what was added.
struct FailingRunner;

impl JobRunner for FailingRunner {
    fn run(
        &self,
        _job: &JobSpec,
        _cancel: &CancelToken,
        _on_progress: &mut dyn FnMut(DownloadProgress),
    ) -> JobOutcome {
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
    /// How many links the last change listed.
    last_count: AtomicUsize,
    /// The copied links announced as read: the video's ID, and whether it started.
    copied: Mutex<Vec<(String, bool)>>,
    /// The copied links announced as needing picking, and what their address says they are.
    to_pick: Mutex<Vec<(String, Option<ListingKind>)>>,
    /// The options as each change saved them.
    options: Mutex<Vec<AddingSettings>>,
    /// Live background Load More events received in order.
    load_more_events: Mutex<Vec<PendingLoadMoreEvent>>,
}

impl PendingListener for CountingListener {
    fn changed(&self, links: &[PendingLink]) {
        self.changes.fetch_add(1, Ordering::SeqCst);
        self.last_count.store(links.len(), Ordering::SeqCst);
    }

    fn copied_link_read(&self, video: &VideoInfo, started: bool) {
        lock(&self.copied).push((video.video_id.clone(), started));
    }

    fn copied_link_to_pick(&self, link: &str, listing: Option<ListingKind>) {
        lock(&self.to_pick).push((link.to_owned(), listing));
    }

    fn options_changed(&self, options: &AddingSettings) {
        lock(&self.options).push(*options);
    }

    fn load_more_event(&self, event: &PendingLoadMoreEvent) {
        lock(&self.load_more_events).push(event.clone());
    }
}

struct Test {
    _folder: tempfile::TempDir,
    database: Arc<Database>,
    history: Arc<History>,
    queue: Arc<DownloadQueue>,
    presets: Arc<PresetManager>,
    settings: Arc<SettingsStore>,
    reader: Arc<FakeReader>,
    listener: Arc<CountingListener>,
    links: Arc<PendingLinks>,
}

impl Test {
    fn new() -> Self {
        Self::with_pause(PauseRange { min: 0, max: 0 })
    }

    /// With this pause between reads of a paced site's links.
    fn with_pause(pause: PauseRange) -> Self {
        Self::with_runner(pause, Arc::new(FailingRunner))
    }

    fn with_runner(pause: PauseRange, runner: Arc<dyn JobRunner>) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let database = Arc::new(Database::open_in_memory().unwrap());
        let history = Arc::new(
            History::new(Arc::clone(&database), folder.path().join("archive.txt")).unwrap(),
        );
        let settings = Arc::new(SettingsStore::open(folder.path().join("settings.json")).unwrap());
        let downloads = folder.path().join("downloads").display().to_string();
        settings
            .update(|settings| {
                // No cookies, so the tests never look at this PC's browsers.
                settings.downloads.cookies_browser = None;
                settings.downloads.folder = Some(downloads.clone());
                let pace = SitePace { at_once: 1, pause };
                settings.downloads.pacing = SitePacing {
                    instagram: pace,
                    x: pace,
                    pixiv: pace,
                    tumblr: pace,
                    fanbox: pace,
                };
            })
            .unwrap();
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
            runner,
            listener: Arc::new(NoQueueEvents),
            source_choices: Arc::new(crate::watched::WatchedChoices::new(Arc::clone(&database))),
        })
        .unwrap();
        let reader = Arc::new(FakeReader::default());
        let listener = Arc::new(CountingListener::default());
        let links = Self::open_links(
            &database, &history, &queue, &presets, &settings, &reader, &listener,
        );
        Self {
            _folder: folder,
            database,
            history,
            queue,
            presets,
            settings,
            reader,
            listener,
            links,
        }
    }

    fn open_links(
        database: &Arc<Database>,
        history: &Arc<History>,
        queue: &Arc<DownloadQueue>,
        presets: &Arc<PresetManager>,
        settings: &Arc<SettingsStore>,
        reader: &Arc<FakeReader>,
        listener: &Arc<CountingListener>,
    ) -> Arc<PendingLinks> {
        PendingLinks::open(PendingServices {
            database: Arc::clone(database),
            history: Arc::clone(history),
            queue: Arc::clone(queue),
            presets: Arc::clone(presets),
            settings: Arc::clone(settings),
            reader: reader.clone() as Arc<dyn LinkReader>,
            listener: listener.clone() as Arc<dyn PendingListener>,
        })
        .unwrap()
    }

    fn reopen(&self) -> Arc<PendingLinks> {
        Self::open_links(
            &self.database,
            &self.history,
            &self.queue,
            &self.presets,
            &self.settings,
            &self.reader,
            &self.listener,
        )
    }

    fn add(&self, links: &[&str]) -> AddedLinks {
        let links: Vec<String> = links.iter().map(|link| (*link).to_owned()).collect();
        self.links.add(&links).unwrap()
    }

    /// Links copied in another app, as the clipboard watcher hands them over.
    fn copy(&self, links: &[&str]) -> AddedLinks {
        let links: Vec<String> = links.iter().map(|link| (*link).to_owned()).collect();
        self.links.catch(&links).unwrap()
    }

    fn download_right_away(&self, on: bool) {
        let options = AddingSettings {
            watch_clipboard: true,
            download_right_away: on,
            ..AddingSettings::default()
        };
        assert_eq!(self.links.set_options(options).unwrap(), options);
    }

    /// Waits until a link was read and then left.
    fn wait_until_gone(&self, link: &str) {
        wait_until(&format!("{link} is read and gone"), || {
            self.reader.reads().iter().any(|read| read == link) && self.link(link).is_none()
        });
    }

    fn record_download(&self, video: &VideoInfo) {
        self.history
            .record(
                video,
                &NewDownload {
                    preset: "Best Video".to_owned(),
                    file_path: format!("{}.mkv", video.video_id),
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

    fn link(&self, link: &str) -> Option<PendingLink> {
        self.links
            .list()
            .into_iter()
            .find(|pending| pending.link == link)
    }

    fn state(&self, link: &str) -> Option<PendingState> {
        self.link(link).map(|pending| pending.state)
    }

    fn wait_until_read(&self, link: &str) {
        wait_until(&format!("{link} is read"), || {
            matches!(
                self.state(link),
                Some(PendingState::Ready | PendingState::Failed | PendingState::NeedsPicking)
            )
        });
    }

    /// Waits until the link was read `reads` times and needs a password, `wrong` when the one tried didn't open it.
    fn wait_until_locked(&self, link: &str, reads: usize, wrong: bool) {
        wait_until(&format!("{link} needs a password"), || {
            self.reader
                .reads()
                .iter()
                .filter(|read| *read == link)
                .count()
                == reads
                && self.link(link).is_some_and(|pending| {
                    pending.state == PendingState::NeedsPassword
                        && pending.error == Some(PreviewError::password_needed(wrong))
                })
        });
    }

    fn unlock(&self, link: &str, password: &str) -> Result<(), DownloadError> {
        let id = self.link(link).unwrap().id;
        self.links.unlock(id, Password::new(password).unwrap())
    }

    fn queued(&self, video_id: &str) -> Option<QueueItem> {
        self.queue
            .items()
            .into_iter()
            .find(|item| item.video.video_id == video_id)
    }
}

const FIRST: &str = "https://www.youtube.com/watch?v=first";
const SECOND: &str = "https://www.youtube.com/watch?v=second";
const THIRD: &str = "https://www.youtube.com/watch?v=third";

/// A YouTube video, an Instagram post for an Instagram link or a shared folder for a MEGA link, whose ID is what ends
/// the link.
fn video_at(link: &str) -> VideoInfo {
    let id = link
        .trim_end_matches('/')
        .rsplit(['=', '/'])
        .next()
        .unwrap()
        .to_owned();
    let post = link.contains("instagram.com");
    let shared = link.contains("mega.nz");
    let (site, site_name) = match (post, shared) {
        (true, _) => ("instagram", "instagram.com"),
        (_, true) => ("mega", "mega.nz"),
        _ => ("youtube", "youtube.com"),
    };
    VideoInfo {
        site: site.to_owned(),
        site_name: site_name.to_owned(),
        video_id: id.clone(),
        url: link.to_owned(),
        title: format!("Title of {id}"),
        uploader: None,
        account: None,
        duration_seconds: (!post && !shared).then_some(10.0),
        upload_date: None,
        thumbnail_url: None,
        best_height: (!post && !shared).then_some(1080),
        post: post.then_some(PostContents {
            images: 2,
            videos: 0,
            others: 0,
        }),
        files: shared.then_some(FileContents {
            count: 3,
            bytes: 1000,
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
    }
}

fn fetched(video: VideoInfo) -> Fetched {
    Fetched {
        video,
        missing_js_runtime: false,
        mirrors: Vec::new(),
    }
}

/// A MEGA folder of three files, all ticked, at `link`.
fn shared_folder_at(link: &str) -> VideoInfo {
    VideoInfo {
        shared_files: ["Pack/a.zip", "Pack/Sub/b.zip", "Pack/c.txt"]
            .iter()
            .map(|path| crate::metadata::SharedFile {
                path: (*path).to_owned(),
                size: 100,
                picked: true,
                thumbnail_url: None,
            })
            .collect(),
        ..video_at(link)
    }
}

fn picked_paths(link: &PendingLink) -> Vec<String> {
    link.preview
        .as_ref()
        .unwrap()
        .video
        .shared_files
        .iter()
        .filter(|file| file.picked)
        .map(|file| file.path.clone())
        .collect()
}

#[test]
fn keeps_the_files_of_a_shared_folder_picked() {
    let test = Test::new();
    let folder = "https://mega.nz/folder/Pack";
    test.reader
        .answer(folder, Ok(fetched(shared_folder_at(folder))));
    test.add(&[folder, FIRST]);
    test.wait_until_read(folder);
    test.wait_until_read(FIRST);
    let id = test.link(folder).unwrap().id;
    assert_eq!(
        picked_paths(&test.link(folder).unwrap()).len(),
        3,
        "every file to start with"
    );

    test.links.set_shared_files(id, &[0, 2, 9]).unwrap();
    assert_eq!(
        picked_paths(&test.link(folder).unwrap()),
        ["Pack/a.zip", "Pack/c.txt"],
        "a place the folder doesn't have is ignored"
    );
    let reopened = test.reopen();
    let kept = reopened
        .list()
        .into_iter()
        .find(|link| link.id == id)
        .unwrap();
    assert_eq!(
        picked_paths(&kept),
        ["Pack/a.zip", "Pack/c.txt"],
        "kept through a restart"
    );
    assert_eq!(
        test.links
            .set_shared_files(test.link(FIRST).unwrap().id, &[0]),
        Err(DownloadError::WrongState),
        "a video lists no files"
    );

    test.links.start(&[id], "best-video").unwrap();
    let queued = test.queued("Pack").expect("started");
    assert_eq!(
        queued.video.picked_shared_files(),
        Some(vec!["Pack/a.zip".to_owned(), "Pack/c.txt".to_owned()])
    );
}

#[test]
fn a_shared_folder_with_nothing_picked_doesnt_start() {
    let test = Test::new();
    let folder = "https://mega.nz/folder/Empty";
    test.reader
        .answer(folder, Ok(fetched(shared_folder_at(folder))));
    test.add(&[folder]);
    test.wait_until_read(folder);
    let id = test.link(folder).unwrap().id;
    test.links.set_shared_files(id, &[]).unwrap();
    assert_eq!(
        test.links.start(&[id], "best-video"),
        Err(DownloadError::NothingPicked)
    );
    assert!(test.queued("Empty").is_none());
}

#[test]
fn a_shared_folder_downloaded_before_ticks_the_files_it_didnt_take() {
    let test = Test::new();
    let folder = "https://mega.nz/folder/Again";
    let video = shared_folder_at(folder);
    test.history
        .record(
            &video,
            &NewDownload {
                preset: String::new(),
                file_path: r"D:\Pack.zip".to_owned(),
                files: vec![crate::history::SavedFile {
                    path: r"D:\Pack.zip".to_owned(),
                    size: Some(100),
                }],
                file_size: Some(100),
                format: None,
                downloaded_at: 1,
                origin: Default::default(),
                kind: DownloadKind::File,
                share_paths: vec!["Pack/a.zip".to_owned()],
                rule_details: Default::default(),
            },
        )
        .unwrap();
    test.reader.answer(folder, Ok(fetched(video)));
    test.add(&[folder]);
    test.wait_until_read(folder);
    assert_eq!(
        picked_paths(&test.link(folder).unwrap()),
        ["Pack/Sub/b.zip", "Pack/c.txt"]
    );
}

#[test]
fn finds_the_links_in_pasted_text() {
    let text = "Look: https://www.youtube.com/watch?v=a, and (youtu.be/b)\n\
        <https://x.com/someone/status/1> twice https://www.youtube.com/watch?v=a\n\
        not links: hello, someone@example.com, ftp://example.com/file, C:\\Videos\\clip.mp4";
    assert_eq!(
        links_in(text),
        [
            "https://www.youtube.com/watch?v=a",
            "https://youtu.be/b",
            "https://x.com/someone/status/1",
        ]
    );
    assert_eq!(links_in("   "), Vec::<String>::new());
}

#[test]
fn takes_only_links_written_out_from_a_copy_of_several_words() {
    // A copy of one word is a link with or without "https://".
    assert_eq!(links_in_copy(" youtu.be/b\r\n"), ["https://youtu.be/b"]);
    assert_eq!(
        links_in_copy("<https://youtu.be/b>"),
        ["https://youtu.be/b"]
    );
    // Among several words, only those written with it: nobody read the text before it was added.
    let text = "Saved as notes.txt. See (https://youtu.be/b), youtu.be/c and e.g.\n\
        HTTPS://x.com/someone/status/1 twice https://youtu.be/b";
    assert_eq!(
        links_in_copy(text),
        ["https://youtu.be/b", "HTTPS://x.com/someone/status/1"]
    );
    assert_eq!(
        links_in_copy("https://youtu.be/b\nhttps://youtu.be/c"),
        ["https://youtu.be/b", "https://youtu.be/c"]
    );
    let none = Vec::<String>::new();
    assert_eq!(links_in_copy("A sentence. Nothing else."), none);
    assert_eq!(links_in_copy("hello"), none);
    assert_eq!(links_in_copy("C:\\Videos\\clip.mp4"), none);
    assert_eq!(links_in_copy("  "), none);
}

#[test]
fn finds_the_page_a_browser_sends() {
    let video = "https://www.youtube.com/watch?v=jNQXAC9IVRw";
    let sent = "tsundoku-dev://add?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DjNQXAC9IVRw";
    assert_eq!(links_in_sent_link(sent), [video]);
    assert_eq!(
        links_in_sent_link(&sent.replace("add?", "add/?")),
        [video],
        "a browser may add a slash"
    );
    assert_eq!(
        links_in_sent_link(&format!(
            "{sent}&url=https%3A%2F%2Fx.com%2Fsomeone%2Fstatus%2F1&url={}",
            "https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DjNQXAC9IVRw"
        )),
        [video, "https://x.com/someone/status/1"],
        "each link once"
    );
    for other in [
        "tsundoku-dev://open?url=https%3A%2F%2Fwww.youtube.com%2F",
        "https://add?url=https%3A%2F%2Fwww.youtube.com%2F",
        "tsundoku-dev://add?link=https%3A%2F%2Fwww.youtube.com%2F",
        "tsundoku-dev://add?url=about%3Ablank",
        "--in-tray",
    ] {
        assert!(links_in_sent_link(other).is_empty(), "{other}");
    }
}

#[test]
fn reads_each_link_once_in_the_order_added() {
    let test = Test::new();
    let added = test.add(&[FIRST, SECOND, "not a link", THIRD]);
    assert_eq!(
        added,
        AddedLinks {
            added: 3,
            already_pending: 0
        }
    );
    for link in [FIRST, SECOND, THIRD] {
        test.wait_until_read(link);
    }
    assert_eq!(test.reader.reads(), [FIRST, SECOND, THIRD]);

    let first = test.link(FIRST).unwrap();
    let preview = first.preview.unwrap();
    assert_eq!(preview.video.video_id, "first");
    assert_eq!(preview.last_download, None);
    assert!(!preview.in_queue);
    assert!(test.listener.changes.load(Ordering::SeqCst) > 0);

    assert_eq!(
        test.add(&[SECOND, "https://www.youtube.com/watch?v=fourth"]),
        AddedLinks {
            added: 1,
            already_pending: 1
        },
        "a link already here is left as it is"
    );
}

#[test]
fn a_tab_names_a_link_whose_page_hides_its_files_name() {
    let test = Test::new();
    let (link, other) = (
        "https://buzzheavier.com/pending0named",
        "https://buzzheavier.com/pending0other",
    );
    let host = crate::hosts::Host::of(link).unwrap();
    for link in [link, other] {
        let share = crate::hosts::windowed::share(host, link);
        test.reader.answer(link, Ok(fetched(share.video_info())));
    }
    test.add(&[link, other]);
    let title = |link: &str| Some(test.link(link)?.preview?.video.title);
    wait_until("both are read", || {
        title(link).is_some() && title(other).is_some()
    });
    assert_eq!(
        title(link).as_deref(),
        Some("buzzheavier.com/pending0named")
    );

    let named = crate::hosts::page_names::learn(link, "Pack.zip - Buzzheavier").unwrap();
    test.links.name_file(&named);
    assert_eq!(title(link).as_deref(), Some("Pack.zip"));
    assert_eq!(
        title(other).as_deref(),
        Some("buzzheavier.com/pending0other")
    );
    assert!(
        test.reopen().list().iter().any(|link| link
            .preview
            .as_ref()
            .is_some_and(|preview| preview.video.title == "Pack.zip")),
        "still there after a restart"
    );
}

/// What the browser started on `page`, from `url`.
fn started_on(page: &str, url: &str, name: &str) -> TakenDirect {
    TakenDirect {
        offer: serde_json::from_value(serde_json::json!({
            "id": format!("o-{name}"),
            "via": "headers",
            "url": url,
            "page": page,
            "name": name,
            "size": 3,
        }))
        .unwrap(),
        browser: Some("Zen".to_owned()),
        size: 3,
        response: None,
    }
}

#[test]
fn a_download_started_on_a_waiting_links_page_is_that_links() {
    let test = Test::new();
    test.queue.set_paused(true).unwrap();
    let (link, other) = (
        "https://buzzheavier.com/f/pending0taken",
        "https://buzzheavier.com/pending0stays",
    );
    let host = crate::hosts::Host::of(link).unwrap();
    for link in [link, other] {
        let share = crate::hosts::windowed::share(host, link);
        test.reader.answer(link, Ok(fetched(share.video_info())));
    }
    test.add(&[link, other]);
    test.wait_until_read(link);
    test.wait_until_read(other);
    let picked = test._folder.path().join("Picked").display().to_string();
    let id = test.link(link).unwrap().id;
    test.links.set_folder(id, Some(picked.clone())).unwrap();

    // An advert's download from the same page isn't the file.
    let page = "https://buzzheavier.com/pending0taken";
    let advert = started_on(page, "https://ads.example.com/setup.exe", "setup.exe");
    test.links.take_browser_download(advert).unwrap();
    assert!(test.link(link).is_some());

    let file = started_on(page, "https://dl.buzzheavier.com/x?v=secret", "Pack.zip");
    let taken = test.links.take_browser_download(file).unwrap();
    assert!(test.link(link).is_none(), "one row, now in Downloads");
    assert!(test.link(other).is_some());
    let items = test.queue.items();
    let item = items.iter().find(|item| item.id == taken).unwrap();
    assert_eq!(item.video.title, "Pack.zip");
    assert_eq!(
        (item.folder.as_str(), item.folder_chosen),
        (picked.as_str(), true)
    );
    assert!(item.direct.is_some());
    assert_eq!(items.len(), 2);
    assert!(
        test.reopen().list().iter().all(|known| known.link != link),
        "gone after a restart too"
    );
}

#[test]
fn starting_a_read_link_puts_it_in_the_queue() {
    let test = Test::new();
    let post = "https://www.instagram.com/p/Post1/";
    let shared = "https://mega.nz/folder/Folder1";
    test.add(&[FIRST, post, shared]);
    for link in [FIRST, post, shared] {
        test.wait_until_read(link);
    }
    let ids: Vec<i64> = test.links.list().iter().map(|link| link.id).collect();

    test.links.start(&ids, "audio-mp3").unwrap();
    assert!(test.links.list().is_empty(), "started links leave");
    let video = test.queued("first").unwrap();
    assert_eq!(video.preset.unwrap().id, "audio-mp3");
    let post = test.queued("Post1").unwrap();
    assert_eq!(post.preset, None, "a post has no preset");
    let shared = test.queued("Folder1").unwrap();
    assert_eq!(shared.preset, None, "nor has a shared folder");
}

#[test]
fn a_links_own_folder_goes_with_it_to_the_queue_and_through_a_restart() {
    let test = Test::new();
    let post = "https://www.instagram.com/p/Post1/";
    test.add(&[FIRST, post]);
    for link in [FIRST, post] {
        test.wait_until_read(link);
    }
    let picked = r"D:\Picked".to_owned();
    for link in test.links.list() {
        test.links
            .set_folder(link.id, Some(picked.clone()))
            .unwrap();
    }
    let reopened = test.reopen();
    assert!(
        reopened
            .list()
            .iter()
            .all(|link| link.folder.as_deref() == Some(picked.as_str())),
        "kept through a restart"
    );

    let ids: Vec<i64> = test.links.list().iter().map(|link| link.id).collect();
    test.links.start(&ids, "best-video").unwrap();
    for video_id in ["first", "Post1"] {
        let item = test.queued(video_id).unwrap();
        assert_eq!(
            (item.folder.as_str(), item.folder_chosen),
            (picked.as_str(), true)
        );
    }
}

#[test]
fn a_links_own_preset_wins() {
    let test = Test::new();
    test.add(&[FIRST]);
    test.wait_until_read(FIRST);
    let id = test.link(FIRST).unwrap().id;
    test.links
        .set_preset(id, Some("best-audio".to_owned()))
        .unwrap();

    test.links.start(&[id], "best-video").unwrap();
    assert_eq!(
        test.queued("first").unwrap().preset.unwrap().id,
        "best-audio"
    );
}

#[test]
fn a_link_started_before_it_is_read_joins_the_queue_once_read() {
    let test = Test::new();
    test.reader.hold(FIRST);
    test.add(&[FIRST]);
    wait_until("it's being read", || {
        test.state(FIRST) == Some(PendingState::Reading)
    });
    let id = test.link(FIRST).unwrap().id;

    test.links.start(&[id], "audio-mp3").unwrap();
    let pending = test.link(FIRST).unwrap();
    assert!(pending.start_when_read);
    assert_eq!(pending.preset_id.as_deref(), Some("audio-mp3"));

    test.reader.release(FIRST);
    wait_until("it's in the queue", || test.queued("first").is_some());
    assert_eq!(
        test.queued("first").unwrap().preset.unwrap().id,
        "audio-mp3"
    );
    wait_until("it leaves", || test.link(FIRST).is_none());
}

/// A rule below the catch-all that matches titles containing `title` and does `actions` (a preset, Download Right
/// Away) without picking a folder.
fn add_rule(test: &Test, title: &str, actions: rules::FolderRule) {
    test.settings
        .update(|settings| {
            let at = settings.rules.list.len() - 1;
            settings.rules.list.insert(
                at,
                rules::FolderRule {
                    conditions: vec![rules::RuleCondition {
                        field: rules::RuleField::Title,
                        operator: rules::RuleOperator::Contains,
                        value: title.to_owned(),
                        case_sensitive: false,
                        join: rules::ConditionJoin::All,
                    }],
                    ..actions
                },
            );
        })
        .unwrap();
}

/// A rule's actions: none, for a test to set the ones it wants.
fn no_actions() -> rules::FolderRule {
    rules::FolderRule {
        id: String::new(),
        name: String::new(),
        enabled: true,
        manual: false,
        conditions: Vec::new(),
        folder: String::new(),
        folder_overrides: Vec::new(),
        file_name: String::new(),
        missing_values: rules::MissingValues::StandIn,
        preset_id: None,
        download_right_away: None,
        unpack: None,
        seed: None,
        torrent_folder: None,
        take_browser: None,
        cookies_from: None,
        inspect_remote_zip: None,
        join: rules::ConditionJoin::All,
    }
}

#[test]
fn a_rule_picks_the_preset_unless_the_link_has_its_own() {
    let test = Test::new();
    add_rule(
        &test,
        "Title of",
        rules::FolderRule {
            preset_id: Some("audio-mp3".to_owned()),
            ..no_actions()
        },
    );
    test.add(&[FIRST, SECOND]);
    test.wait_until_read(FIRST);
    test.wait_until_read(SECOND);
    let first = test.link(FIRST).unwrap().id;
    let second = test.link(SECOND).unwrap().id;
    test.links
        .set_preset(second, Some("best-audio".to_owned()))
        .unwrap();

    test.reader.hold(THIRD);
    test.add(&[THIRD]);
    wait_until("the third is being read", || {
        test.state(THIRD) == Some(PendingState::Reading)
    });
    let third = test.link(THIRD).unwrap().id;
    test.links
        .start(&[first, second, third], "1080p-mp4")
        .unwrap();
    test.reader.release(THIRD);
    wait_until("the third is in the queue", || {
        test.queued("third").is_some()
    });

    let preset_of = |id: &str| test.queued(id).unwrap().preset.unwrap().id;
    assert_eq!(
        preset_of("first"),
        "audio-mp3",
        "the rule's, over Start All's"
    );
    assert_eq!(preset_of("second"), "best-audio", "the link's own");
    assert_eq!(
        preset_of("third"),
        "audio-mp3",
        "started before it was read, the rule's"
    );
}

#[test]
fn a_rule_picks_the_preset_by_the_name_a_link_was_renamed_to() {
    let test = Test::new();
    add_rule(
        &test,
        "Podcast",
        rules::FolderRule {
            preset_id: Some("audio-mp3".to_owned()),
            ..no_actions()
        },
    );
    test.add(&[FIRST]);
    test.wait_until_read(FIRST);
    let first = test.link(FIRST).unwrap().id;
    test.links
        .rename(first, Some("Weekly Podcast".to_owned()))
        .unwrap();
    test.links.start(&[first], "1080p-mp4").unwrap();
    let queued = test.queued("first").unwrap();
    assert_eq!(queued.preset.unwrap().id, "audio-mp3");
    assert_eq!(queued.video.title, "Weekly Podcast");
}

#[test]
fn a_rule_picked_for_a_link_decides_what_it_sets_through_a_restart_and_into_the_queue() {
    let test = Test::new();
    add_rule(
        &test,
        "Title of",
        rules::FolderRule {
            preset_id: Some("audio-mp3".to_owned()),
            ..no_actions()
        },
    );
    add_rule(
        &test,
        "matches nothing",
        rules::FolderRule {
            id: "rule-8".to_owned(),
            folder: r"D:\Picked".to_owned(),
            preset_id: Some("best-audio".to_owned()),
            ..no_actions()
        },
    );
    test.add(&[FIRST, SECOND]);
    test.wait_until_read(FIRST);
    test.wait_until_read(SECOND);
    let first = test.link(FIRST).unwrap().id;
    let second = test.link(SECOND).unwrap().id;
    test.links
        .set_rule(first, Some("rule-8".to_owned()))
        .unwrap();
    test.links
        .set_rule(second, Some("rule-8".to_owned()))
        .unwrap();
    test.links.set_rule(second, Some("  ".to_owned())).unwrap();
    let reopened = test.reopen();
    let rule_of = |id: i64| {
        reopened
            .list()
            .into_iter()
            .find(|link| link.id == id)
            .and_then(|link| link.rule_id)
    };
    assert_eq!(
        rule_of(first).as_deref(),
        Some("rule-8"),
        "kept through a restart"
    );
    assert_eq!(rule_of(second), None, "a blank one is none");

    test.links.start(&[first, second], "1080p-mp4").unwrap();
    let picked = test.queued("first").unwrap();
    assert_eq!(
        (
            picked.folder.as_str(),
            picked.folder_chosen,
            picked.preset.unwrap().id.as_str(),
            picked.rule_id.as_deref()
        ),
        (r"D:\Picked", false, "best-audio", Some("rule-8")),
        "the picked rule's folder and preset, over the matching rule's"
    );
    let usual = test.queued("second").unwrap();
    assert_eq!(usual.preset.unwrap().id, "audio-mp3");
    assert_ne!(usual.folder, r"D:\Picked");
}

#[test]
fn a_rules_deleted_preset_is_passed_over() {
    let test = Test::new();
    add_rule(
        &test,
        "Title of",
        rules::FolderRule {
            preset_id: Some("custom-9".to_owned()),
            ..no_actions()
        },
    );
    test.add(&[FIRST]);
    test.wait_until_read(FIRST);
    let id = test.link(FIRST).unwrap().id;
    test.links.start(&[id], "best-audio").unwrap();
    assert_eq!(
        test.queued("first").unwrap().preset.unwrap().id,
        "best-audio"
    );
}

#[test]
fn a_rule_turns_download_right_away_on_or_off() {
    let test = Test::new();
    test.download_right_away(false);
    add_rule(
        &test,
        "first",
        rules::FolderRule {
            download_right_away: Some(true),
            preset_id: Some("best-audio".to_owned()),
            ..no_actions()
        },
    );
    add_rule(
        &test,
        "second",
        rules::FolderRule {
            download_right_away: Some(false),
            ..no_actions()
        },
    );

    test.copy(&[FIRST]);
    wait_until("the copied first is in the queue", || {
        test.queued("first").is_some()
    });
    assert_eq!(
        test.queued("first").unwrap().preset.unwrap().id,
        "best-audio",
        "with the rule's preset"
    );
    test.links.add_sent(&[THIRD.to_owned()]).unwrap();
    test.wait_until_read(THIRD);
    assert!(test.queued("third").is_none(), "no rule: Settings, off");
    let pasted = "https://www.youtube.com/watch?v=first-pasted";
    test.add(&[pasted]);
    test.wait_until_read(pasted);
    assert!(
        test.queued("first-pasted").is_none(),
        "a link added by hand still waits"
    );

    test.download_right_away(true);
    test.links.add_sent(&[SECOND.to_owned()]).unwrap();
    test.wait_until_read(SECOND);
    assert!(test.queued("second").is_none(), "the rule turns it off");
    let post = "https://www.instagram.com/p/Post1/";
    test.links.add_sent(&[post.to_owned()]).unwrap();
    wait_until("the sent post is in the queue", || {
        test.queued("Post1").is_some()
    });
}

#[test]
fn a_sent_link_still_follows_download_right_away_after_a_restart() {
    let test = Test::new();
    test.download_right_away(true);
    test.reader.hold(FIRST);
    test.links.add_sent(&[FIRST.to_owned()]).unwrap();
    wait_until("it's being read", || {
        test.state(FIRST) == Some(PendingState::Reading)
    });
    assert!(test.link(FIRST).unwrap().start_when_read);
    let reopened = test.reopen();
    assert!(reopened.list()[0].start_when_read);
    test.download_right_away(false);
    assert!(
        !reopened.list()[0].start_when_read,
        "it goes by Download Right Away, not a start"
    );
    test.reader.release(FIRST);
}

#[test]
fn a_link_downloaded_before_waits_for_the_user_even_when_started() {
    let test = Test::new();
    test.record_download(&video_at(FIRST));
    test.reader.hold(FIRST);
    test.add(&[FIRST]);
    wait_until("it's being read", || {
        test.state(FIRST) == Some(PendingState::Reading)
    });
    let id = test.link(FIRST).unwrap().id;
    test.links.start(&[id], "best-video").unwrap();

    test.reader.release(FIRST);
    test.wait_until_read(FIRST);
    let pending = test.link(FIRST).unwrap();
    assert!(!pending.start_when_read);
    assert!(pending.preview.unwrap().last_download.is_some());
    assert!(test.queued("first").is_none());

    test.links.start(&[id], "best-video").unwrap();
    let queued = test.queued("first").unwrap();
    assert!(
        queued.overwrite,
        "started again with the same preset, it replaces the file"
    );
}

#[test]
fn a_link_that_couldnt_be_read_can_be_read_again() {
    let test = Test::new();
    let error = PreviewError::Network {
        detail: "offline".to_owned(),
    };
    test.reader.answer(FIRST, Err(error.clone()));
    test.add(&[FIRST]);
    test.wait_until_read(FIRST);
    let failed = test.link(FIRST).unwrap();
    assert_eq!(failed.state, PendingState::Failed);
    assert_eq!(failed.error, Some(error));

    test.links.start(&[failed.id], "best-video").unwrap();
    assert!(test.queued("first").is_none(), "it isn't started");

    test.reader.answer(FIRST, Ok(fetched(video_at(FIRST))));
    test.links.read_again(failed.id).unwrap();
    wait_until("it's read", || {
        test.state(FIRST) == Some(PendingState::Ready)
    });
    assert_eq!(test.link(FIRST).unwrap().error, None);
    assert_eq!(
        test.links.read_again(failed.id),
        Err(DownloadError::WrongState)
    );
}

#[test]
fn a_link_that_waits_for_a_browser_is_read_once_that_one_is_open() {
    let test = Test::new();
    let error = PreviewError::BrowserClosed {
        browser: "Dia".to_owned(),
    };
    test.reader.answer(FIRST, Err(error.clone()));
    test.add(&[FIRST]);
    test.wait_until_read(FIRST);
    test.reader.answer(FIRST, Ok(fetched(video_at(FIRST))));

    test.links.browser_connected(Some("Zen"));
    assert_eq!(test.link(FIRST).unwrap().error, Some(error));

    test.links.browser_connected(Some("Dia"));
    wait_until("it's read", || {
        test.state(FIRST) == Some(PendingState::Ready)
    });
}

#[test]
fn links_come_back_after_a_restart() {
    let test = Test::new();
    test.add(&[FIRST]);
    test.wait_until_read(FIRST);
    test.reader.hold(SECOND);
    test.add(&[SECOND]);
    wait_until("the second is being read", || {
        test.state(SECOND) == Some(PendingState::Reading)
    });

    test.reader.release(SECOND);
    let reopened = test.reopen();
    let links = reopened.list();
    assert_eq!(links.len(), 2);
    assert_eq!(links[0].link, FIRST);
    assert_eq!(links[0].state, PendingState::Ready);
    assert_eq!(links[0].preview.as_ref().unwrap().video.video_id, "first");
    wait_until("the second is read again", || {
        reopened
            .list()
            .iter()
            .any(|link| link.link == SECOND && link.state == PendingState::Ready)
    });
}

#[test]
fn a_paced_sites_links_wait_while_others_are_read() {
    let test = Test::with_pause(PauseRange { min: 1, max: 1 });
    let first_post = "https://www.instagram.com/p/One/";
    let second_post = "https://www.instagram.com/p/Two/";
    test.add(&[first_post, second_post, FIRST]);
    for link in [first_post, second_post, FIRST] {
        test.wait_until_read(link);
    }
    let reads = test.reader.reads();
    assert_eq!(reads.len(), 3);
    assert!(reads[..2].contains(&first_post.to_owned()));
    assert!(reads[..2].contains(&FIRST.to_owned()));
    assert_eq!(reads[2], second_post);
    let gap = test.reader.read_at(second_post) - test.reader.read_at(first_post);
    assert!(gap >= Duration::from_secs(1), "waited {gap:?}");
}

#[test]
fn a_site_that_asks_to_slow_down_is_read_again_once_its_wait_ends() {
    let test = Test::new();
    let busy = "https://www.instagram.com/p/Busy/";
    let next = "https://www.instagram.com/p/Next/";
    test.reader.answer(
        busy,
        Err(PreviewError::too_many_requests(
            "HttpError: '429 Too Many Requests'".to_owned(),
        )),
    );
    test.add(&[busy, next, FIRST]);
    test.wait_until_read(FIRST);
    wait_until("busy waits for its site", || {
        test.link(busy)
            .is_some_and(|link| link.state == PendingState::Waiting && link.hold.is_some())
    });
    let pending = test.link(busy).unwrap();
    assert_eq!(pending.state, PendingState::Waiting, "it didn't fail");
    assert_eq!(pending.error, None);
    assert_eq!(
        pending.hold.map(|wait| wait.site),
        Some("Instagram".to_owned())
    );
    assert!(
        test.link(next).unwrap().hold.is_some(),
        "the site's other links wait too"
    );
    let reads = test.reader.reads();
    assert_eq!(reads.len(), 2, "other sites' links are read meanwhile");
    assert!(reads.contains(&busy.to_owned()));
    assert!(reads.contains(&FIRST.to_owned()));
    assert!(test.link(FIRST).unwrap().hold.is_none());
    assert!(
        test.queue.site_wait(next).is_some(),
        "the site's downloads wait too"
    );

    lock(&test.reader.answers).remove(busy);
    test.queue.end_site_waits();
    test.wait_until_read(busy);
    test.wait_until_read(next);
    assert_eq!(test.state(busy), Some(PendingState::Ready));
}

#[test]
fn the_same_video_from_two_links_is_kept_once() {
    let test = Test::new();
    let short = "https://youtu.be/first";
    test.add(&[FIRST, short]);
    test.wait_until_read(FIRST);
    wait_until("the second link is read", || test.reader.reads().len() == 2);
    wait_until("it's dropped", || test.links.list().len() == 1);
    assert_eq!(test.links.list()[0].link, FIRST);
}

#[test]
fn removing_a_link_being_read_stops_reading_it() {
    let test = Test::new();
    test.reader.hold(FIRST);
    test.add(&[FIRST, SECOND]);
    wait_until("it's being read", || {
        test.state(FIRST) == Some(PendingState::Reading)
    });
    let id = test.link(FIRST).unwrap().id;

    test.links.remove(&[id]).unwrap();
    assert!(test.link(FIRST).is_none());
    test.wait_until_read(SECOND);
    assert!(test.link(FIRST).is_none(), "it doesn't come back once read");
    assert_eq!(test.reopen().list().len(), 1, "nor after a restart");
}

#[test]
fn undo_puts_removed_links_back_as_they_were() {
    let test = Test::new();
    test.reader.answer(THIRD, Err(PreviewError::Playlist));
    test.add(&[FIRST, SECOND, THIRD]);
    for link in [FIRST, SECOND, THIRD] {
        test.wait_until_read(link);
    }
    let first = test.link(FIRST).unwrap().id;
    let third = test.link(THIRD).unwrap().id;
    test.links
        .set_preset(first, Some("best-audio".to_owned()))
        .unwrap();
    let before = test.links.list();

    assert_eq!(test.links.remove(&[first, third]).unwrap(), 2);
    assert_eq!(test.links.list().len(), 1);
    assert_eq!(test.links.restore_removed().unwrap(), 2);
    assert_eq!(
        test.links.list(),
        before,
        "the same IDs, places, preset and what was read"
    );
    assert_eq!(test.reader.reads().len(), 3, "nothing is read again");
    assert_eq!(test.reopen().list(), before, "saved as before");
    assert_eq!(test.links.restore_removed().unwrap(), 0, "only once");
}

#[test]
fn undo_leaves_out_links_added_again_meanwhile() {
    let test = Test::new();
    test.add(&[FIRST, SECOND, THIRD]);
    for link in [FIRST, SECOND, THIRD] {
        test.wait_until_read(link);
    }
    let ids: Vec<i64> = test.links.list().iter().map(|link| link.id).collect();
    assert_eq!(test.links.remove(&ids).unwrap(), 3);
    // The first by the same address, the second's video by another.
    let short = "https://youtu.be/second";
    test.add(&[FIRST, short]);
    test.wait_until_read(FIRST);
    test.wait_until_read(short);

    assert_eq!(test.links.restore_removed().unwrap(), 1);
    let links: Vec<String> = test
        .links
        .list()
        .into_iter()
        .map(|link| link.link)
        .collect();
    assert_eq!(links, [THIRD, FIRST, short]);
}

#[test]
fn undo_reads_again_a_link_removed_while_it_was_read() {
    let test = Test::new();
    test.reader.hold(FIRST);
    test.add(&[FIRST]);
    wait_until("it's being read", || {
        test.state(FIRST) == Some(PendingState::Reading)
    });
    let id = test.link(FIRST).unwrap().id;

    test.links.remove(&[id]).unwrap();
    assert_eq!(test.links.restore_removed().unwrap(), 1);
    assert_eq!(test.link(FIRST).unwrap().id, id);
    test.reader.release(FIRST);
    wait_until("it's read again", || {
        test.state(FIRST) == Some(PendingState::Ready)
    });
    assert_eq!(test.reader.reads(), [FIRST, FIRST]);
}

#[test]
fn a_copied_link_is_read_only_by_sites_the_tools_know() {
    let test = Test::new();
    test.copy(&[FIRST]);
    test.add(&[SECOND]);
    test.wait_until_read(FIRST);
    test.wait_until_read(SECOND);
    assert!(!test.reader.read_any_page(FIRST));
    assert!(
        test.reader.read_any_page(SECOND),
        "a link added by hand may be any page"
    );
    assert!(test.link(FIRST).unwrap().caught);
    assert!(!test.link(SECOND).unwrap().caught);
}

#[test]
fn a_copied_link_with_nothing_to_download_leaves_quietly() {
    let test = Test::new();
    let unsupported = "https://github.com/Fuzen777/Tsundoku";
    let article = "https://www.bbc.com/news/articles/an-article";
    test.reader
        .answer(unsupported, Err(PreviewError::UnsupportedSite));
    test.reader.answer(
        article,
        Err(PreviewError::NoVideo {
            detail: "No video formats found".to_owned(),
        }),
    );
    let short_link = "https://bit.ly/an-article";
    test.reader.answer(
        short_link,
        Err(PreviewError::ShortLinkToUnsupportedSite {
            site: "Bitly".to_owned(),
            target: "example.com".to_owned(),
        }),
    );
    let account = "https://x.com/NASA";
    test.reader.answer(
        account,
        Err(PreviewError::NotListable {
            site: "X".to_owned(),
        }),
    );
    test.copy(&[unsupported, article, short_link, account, FIRST]);
    for link in [unsupported, article, short_link, account] {
        test.wait_until_gone(link);
    }
    test.wait_until_read(FIRST);
    assert_eq!(test.links.list().len(), 1);
    assert_eq!(test.reopen().list().len(), 1, "they're gone for good");

    test.reader
        .answer(SECOND, Err(PreviewError::UnsupportedSite));
    test.add(&[SECOND]);
    test.wait_until_read(SECOND);
    assert_eq!(
        test.state(SECOND),
        Some(PendingState::Failed),
        "a link added by hand stays to say why"
    );
}

#[test]
fn a_copied_link_that_needs_a_fix_stays_to_say_so() {
    let test = Test::new();
    let post = "https://www.instagram.com/p/Private/";
    let error = PreviewError::SignInRequired {
        detail: "login required".to_owned(),
        site: Some("Instagram".to_owned()),
        cookies: SignInCookies::NotSignedIn,
    };
    test.reader.answer(post, Err(error.clone()));
    test.copy(&[post]);
    test.wait_until_read(post);
    let pending = test.link(post).unwrap();
    assert_eq!(pending.state, PendingState::Failed);
    assert_eq!(pending.error, Some(error));
}

#[test]
fn a_copied_file_host_link_tsundoku_cant_read_stays_to_say_so() {
    let test = Test::new();
    let link = "https://www.mediafire.com/some/new/form/of/link";
    let error = PreviewError::LinkNotRecognized {
        site: "MediaFire".to_owned(),
    };
    test.reader.answer(link, Err(error.clone()));
    test.copy(&[link]);
    test.wait_until_read(link);
    let pending = test.link(link).unwrap();
    assert_eq!(pending.state, PendingState::Failed);
    assert_eq!(pending.error, Some(error));
}

#[test]
fn a_copied_link_downloaded_or_queued_already_leaves_quietly() {
    let test = Test::new();
    // The history and the queue have these by the same address, so they're never read.
    test.record_download(&video_at(FIRST));
    test.queue
        .add(video_at(THIRD), "best-video", false)
        .unwrap();
    assert_eq!(test.copy(&[FIRST, THIRD]).added, 0);

    // This one is read to find it's the second video, downloaded before by another address.
    test.record_download(&video_at(SECOND));
    let short = "https://youtu.be/second";
    test.copy(&[short]);
    test.wait_until_gone(short);
    assert!(test.links.list().is_empty());
    assert_eq!(test.reader.reads(), [short]);
}

#[test]
fn download_right_away_starts_copied_links_once_read() {
    let test = Test::new();
    test.download_right_away(true);
    let post = "https://www.instagram.com/p/Post1/";
    test.copy(&[FIRST, post]);
    wait_until("both are in the queue", || {
        test.queued("first").is_some() && test.queued("Post1").is_some()
    });
    assert!(test.links.list().is_empty());
    let default_id = test.presets.overview().default_id;
    assert_eq!(test.queued("first").unwrap().preset.unwrap().id, default_id);

    test.add(&[SECOND]);
    test.wait_until_read(SECOND);
    assert_eq!(
        test.state(SECOND),
        Some(PendingState::Ready),
        "a link added by hand waits to be started"
    );

    test.download_right_away(false);
    test.copy(&[THIRD]);
    test.wait_until_read(THIRD);
    assert!(
        test.queued("third").is_none(),
        "without it, a copied link waits too"
    );
}

#[test]
fn a_copied_link_is_still_copied_after_a_restart() {
    let test = Test::new();
    test.reader.hold(FIRST);
    test.copy(&[FIRST]);
    wait_until("it's being read", || {
        test.state(FIRST) == Some(PendingState::Reading)
    });
    test.reader.release(FIRST);
    let reopened = test.reopen();
    assert!(reopened.list()[0].caught);
}

#[test]
fn links_sent_from_the_shortcut_or_a_browser_are_added_as_if_pasted() {
    let test = Test::new();
    test.download_right_away(true);
    let unsupported = "https://github.com/Fuzen777/Tsundoku";
    test.reader
        .answer(unsupported, Err(PreviewError::UnsupportedSite));
    test.record_download(&video_at(SECOND));
    let links: Vec<String> = [FIRST, SECOND, unsupported]
        .iter()
        .map(|link| (*link).to_owned())
        .collect();
    assert_eq!(test.links.add_sent(&links).unwrap().added, 3);

    wait_until("the first is in the queue", || {
        test.queued("first").is_some()
    });
    test.wait_until_read(SECOND);
    test.wait_until_read(unsupported);
    assert_eq!(
        test.state(SECOND),
        Some(PendingState::Ready),
        "downloaded before, it waits"
    );
    assert_eq!(
        test.state(unsupported),
        Some(PendingState::Failed),
        "it shows why, as a pasted link does"
    );
    assert!(test.reader.read_any_page(unsupported));

    test.download_right_away(false);
    test.links.add_sent(&[THIRD.to_owned()]).unwrap();
    test.wait_until_read(THIRD);
    assert!(test.queued("third").is_none());
}

#[test]
fn start_all_takes_what_the_pending_view_offers() {
    let test = Test::new();
    test.record_download(&video_at(SECOND));
    test.reader.answer(
        THIRD,
        Err(PreviewError::Network {
            detail: "offline".to_owned(),
        }),
    );
    test.add(&[FIRST, SECOND, THIRD]);
    for link in [FIRST, SECOND, THIRD] {
        test.wait_until_read(link);
    }
    let copied = "https://www.youtube.com/watch?v=copied";
    test.reader.hold(copied);
    test.copy(&[copied]);
    wait_until("the copy is being checked", || {
        test.state(copied) == Some(PendingState::Reading)
    });

    assert_eq!(test.links.start_all("best-video").unwrap(), 1);
    assert!(test.queued("first").is_some());
    assert!(test.queued("second").is_none());
    assert!(test.link(copied).is_some_and(|link| !link.start_when_read));
    test.reader.release(copied);
}

#[test]
fn copied_links_are_announced_once_read() {
    let test = Test::new();
    test.copy(&[FIRST]);
    test.wait_until_read(FIRST);
    test.download_right_away(true);
    test.copy(&[SECOND]);
    wait_until("the second is in the queue", || {
        test.queued("second").is_some()
    });
    test.add(&[THIRD]);
    test.wait_until_read(THIRD);
    assert_eq!(
        *lock(&test.listener.copied),
        [("first".to_owned(), false), ("second".to_owned(), true)],
        "a pasted link isn't announced"
    );
}

#[test]
fn saved_options_are_announced_and_kept() {
    let test = Test::new();
    assert_eq!(
        test.links.options(),
        AddingSettings {
            watch_clipboard: false,
            download_right_away: false,
            clipboard_shortcut: None,
            notify: true,
            notify_failures: true,
            notify_finished: true,
            click_n_load: false,
            pick_in_full_page: true,
            custom_notifications: true,
            desktop_notification_mode: DesktopNotificationMode::Custom,
            notification_corner: NotificationCorner::Br,
            notification_show_countdown: true,
            notification_sound: false,
            notification_keep_history: true,
            prefetch_profiles: false,
        },
        "everything starts off but notifications and full-page pickers"
    );
    let options = AddingSettings {
        watch_clipboard: true,
        clipboard_shortcut: Some(ClipboardShortcut::CtrlAltD),
        ..AddingSettings::default()
    };
    test.links.set_options(options).unwrap();
    assert_eq!(*lock(&test.listener.options), [options]);
    assert_eq!(test.settings.get().adding, options);
}

/// Links read from files dropped on the window, as the window hands them over.
fn from_files(test: &Test, links: &[&str]) -> AddedLinks {
    let links: Vec<String> = links.iter().map(|link| (*link).to_owned()).collect();
    test.links.add_from_files(&links).unwrap()
}

#[test]
fn links_from_a_file_are_checked_as_copied_links_are() {
    let test = Test::new();
    let unsupported = "https://github.com/Fuzen777/Tsundoku";
    test.reader
        .answer(unsupported, Err(PreviewError::UnsupportedSite));
    test.reader.hold(FIRST);
    test.record_download(&video_at(SECOND));
    from_files(&test, &[unsupported, FIRST, SECOND]);
    let first = test.link(FIRST).unwrap();
    assert!(first.from_file && !first.caught);
    assert!(
        !starts_with_all(&first),
        "counted as being checked until it's read"
    );
    test.reader.release(FIRST);

    test.wait_until_gone(unsupported);
    test.wait_until_read(FIRST);
    test.wait_until_read(SECOND);
    assert!(
        !test.reader.read_any_page(FIRST),
        "read only by sites the tools know"
    );
    let second = test.link(SECOND).unwrap();
    assert!(
        second.preview.unwrap().last_download.is_some(),
        "one downloaded before stays, marked, as one added by hand does"
    );
    assert!(
        lock(&test.listener.copied).is_empty(),
        "nothing is announced"
    );
    assert!(
        test.reopen().list().iter().all(|link| link.from_file),
        "still from a file after a restart"
    );
}

#[test]
fn links_a_page_sent_are_read_and_never_start_by_themselves() {
    let test = Test::new();
    test.download_right_away(true);
    let unsupported = "https://github.com/Fuzen777/Tsundoku";
    test.reader
        .answer(unsupported, Err(PreviewError::UnsupportedSite));
    test.reader.hold(FIRST);
    test.record_download(&video_at(SECOND));
    let links: Vec<String> = [unsupported, FIRST, SECOND]
        .iter()
        .map(|link| (*link).to_owned())
        .collect();
    assert_eq!(test.links.add_from_page(&links).unwrap().added, 3);
    let first = test.link(FIRST).unwrap();
    assert!(first.from_page && !first.from_file && !first.caught);
    assert!(!first.start_when_read);
    assert!(
        !starts_with_all(&first),
        "counted as being checked until it's read"
    );
    test.reader.release(FIRST);

    test.wait_until_gone(unsupported);
    test.wait_until_read(FIRST);
    test.wait_until_read(SECOND);
    assert!(
        !test.reader.read_any_page(FIRST),
        "read only by sites the tools know"
    );
    assert_eq!(test.state(FIRST), Some(PendingState::Ready));
    assert!(
        test.queued("first").is_none(),
        "it waits to be started, though Download Right Away is on"
    );
    assert!(
        test.link(SECOND)
            .unwrap()
            .preview
            .unwrap()
            .last_download
            .is_some(),
        "one downloaded before stays, marked"
    );
    assert!(
        lock(&test.listener.copied).is_empty(),
        "nothing is announced"
    );
    assert!(
        test.reopen().list().iter().all(|link| link.from_page),
        "still sent by a page after a restart"
    );
}

#[test]
fn a_link_from_a_file_that_needs_a_fix_stays_to_say_so() {
    let test = Test::new();
    let post = "https://www.instagram.com/p/Private/";
    let error = PreviewError::SignInRequired {
        detail: "login required".to_owned(),
        site: Some("Instagram".to_owned()),
        cookies: SignInCookies::NotSignedIn,
    };
    test.reader.answer(post, Err(error.clone()));
    from_files(&test, &[post]);
    test.wait_until_read(post);
    assert_eq!(test.link(post).unwrap().error, Some(error));
}

#[test]
fn many_links_are_saved_together_each_once() {
    let test = Test::new();
    let links: Vec<String> = (0..1500)
        .map(|number| format!("https://www.youtube.com/watch?v=v{}", number % 1000))
        .collect();
    let started = Instant::now();
    let added = test.links.add_from_files(&links).unwrap();
    assert_eq!(
        added,
        AddedLinks {
            added: 1000,
            already_pending: 500
        }
    );
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "saved in one go, not one by one: {:?}",
        started.elapsed()
    );
    assert_eq!(test.reopen().list().len(), 1000);
}

#[test]
fn a_burst_of_changes_sends_a_few_notices_and_then_the_last() {
    let test = Test::new();
    let before = test.listener.changes.load(Ordering::SeqCst);
    for number in 0..100 {
        test.add(&[&format!("https://www.youtube.com/watch?v=burst{number}")]);
    }
    wait_until("every link is read", || {
        test.links
            .list()
            .iter()
            .all(|link| link.state == PendingState::Ready)
    });
    // Adding and reading 100 links changed the list 300 times.
    let sent = test.listener.changes.load(Ordering::SeqCst) - before;
    assert!(sent < 60, "{sent} notices");
    wait_until("the last notice lists every link", || {
        test.listener.last_count.load(Ordering::SeqCst) == 100 && test.links.list().len() == 100
    });
}

#[test]
fn a_link_that_needs_a_password_waits_for_one_and_opens_with_it() {
    let test = Test::new();
    test.reader.lock_with(FIRST, "pw");
    test.reader.lock_with(SECOND, "pw");
    test.add(&[FIRST]);
    test.download_right_away(true);
    test.copy(&[SECOND]);
    test.wait_until_locked(FIRST, 1, false);
    test.wait_until_locked(SECOND, 1, false);
    assert!(
        test.link(SECOND).unwrap().caught,
        "a copied link that needs one stays, though Download Right Away is on"
    );
    assert!(!starts_with_all(&test.link(FIRST).unwrap()));
    assert_eq!(test.links.start_all("best-video").unwrap(), 0);
    assert!(test.queue.items().is_empty(), "Start All leaves it");

    test.unlock(FIRST, "nope").unwrap();
    test.wait_until_locked(FIRST, 2, true);
    assert_eq!(
        test.reader.passwords_given(FIRST),
        [None, Some("nope".to_owned())]
    );
    // It needs a password through a restart, without the wrong one.
    let reopened = test.reopen();
    let after_restart = reopened
        .list()
        .into_iter()
        .find(|pending| pending.link == FIRST)
        .unwrap();
    assert_eq!(after_restart.state, PendingState::NeedsPassword);
    drop(reopened);

    test.unlock(FIRST, "pw").unwrap();
    test.wait_until_read(FIRST);
    assert_eq!(test.state(FIRST), Some(PendingState::Ready));
    assert_eq!(
        test.unlock(FIRST, "pw"),
        Err(DownloadError::WrongState),
        "it's open"
    );
    let id = test.link(FIRST).unwrap().id;
    test.links.start(&[id], "best-video").unwrap();
    wait_until("it's in the queue", || test.queued("first").is_some());
    assert_eq!(
        test.queued("first")
            .unwrap()
            .password
            .as_ref()
            .map(Password::reveal),
        Some("pw"),
        "the password goes with it"
    );

    // The copied one, once opened, downloads right away as Download Right Away says.
    test.unlock(SECOND, "pw").unwrap();
    wait_until("it's in the queue", || test.queued("second").is_some());
    assert_eq!(
        test.queued("second")
            .unwrap()
            .password
            .as_ref()
            .map(Password::reveal),
        Some("pw")
    );
}

#[test]
fn a_started_link_that_needs_a_password_starts_once_one_opens_it() {
    let test = Test::new();
    test.reader.lock_with(FIRST, "pw");
    test.reader.hold(FIRST);
    test.add(&[FIRST]);
    wait_until("it's being read", || {
        test.state(FIRST) == Some(PendingState::Reading)
    });
    let id = test.link(FIRST).unwrap().id;
    test.links.start(&[id], "audio-mp3").unwrap();
    test.reader.release(FIRST);
    test.wait_until_locked(FIRST, 1, false);
    assert!(test.link(FIRST).unwrap().start_when_read, "still started");
    assert!(test.queued("first").is_none());

    test.unlock(FIRST, "pw").unwrap();
    wait_until("it's in the queue", || test.queued("first").is_some());
    let queued = test.queued("first").unwrap();
    assert_eq!(queued.preset.unwrap().id, "audio-mp3");
    assert_eq!(queued.password.as_ref().map(Password::reveal), Some("pw"));
    wait_until("it leaves", || test.link(FIRST).is_none());
}

#[test]
fn a_password_typed_for_a_link_is_read_before_the_links_waiting() {
    let test = Test::new();
    test.reader.lock_with(FIRST, "pw");
    test.add(&[FIRST]);
    test.wait_until_locked(FIRST, 1, false);
    test.reader.hold(SECOND);
    test.add(&[SECOND, THIRD]);
    wait_until("the second is being read", || {
        test.state(SECOND) == Some(PendingState::Reading)
    });
    test.unlock(FIRST, "pw").unwrap();
    test.reader.release(SECOND);
    test.wait_until_read(THIRD);
    assert_eq!(test.reader.reads(), [FIRST, SECOND, FIRST, THIRD]);
}

#[test]
fn a_link_downloaded_with_a_password_opens_with_it_again() {
    let test = Test::new();
    test.reader.lock_with(FIRST, "pw");
    test.history
        .record_opened_with(
            &video_at(FIRST),
            &NewDownload {
                preset: "Best Video".to_owned(),
                file_path: "first.mkv".to_owned(),
                files: Vec::new(),
                file_size: None,
                format: None,
                downloaded_at: 1,
                origin: Default::default(),
                kind: DownloadKind::Video,
                share_paths: Vec::new(),
                rule_details: Default::default(),
            },
            Password::new("pw").as_ref(),
        )
        .unwrap();
    test.add(&[FIRST]);
    test.wait_until_read(FIRST);
    assert_eq!(
        test.state(FIRST),
        Some(PendingState::Ready),
        "without asking"
    );
    assert_eq!(test.reader.passwords_given(FIRST), [Some("pw".to_owned())]);
}

#[test]
fn a_link_that_needs_a_password_is_tried_with_the_known_ones_before_asking() {
    let test = Test::new();
    test.settings
        .update(|settings| {
            settings.downloads.unpack.passwords = vec!["nope".to_owned(), "pw".to_owned()];
        })
        .unwrap();
    test.reader.lock_with(FIRST, "pw");
    test.reader.lock_with(SECOND, "another");
    test.add(&[FIRST, SECOND]);
    test.wait_until_read(FIRST);
    assert_eq!(
        test.state(FIRST),
        Some(PendingState::Ready),
        "without asking"
    );
    assert_eq!(
        test.reader.passwords_given(FIRST),
        [None, Some("nope".to_owned()), Some("pw".to_owned())],
        "the list's, in order, until one opens it"
    );
    // None opens the second: it asks, saying how many were tried.
    wait_until("the second asks", || {
        test.link(SECOND).is_some_and(|pending| {
            pending.state == PendingState::NeedsPassword
                && pending.error
                    == Some(PreviewError::PasswordNeeded {
                        wrong: false,
                        tried: 2,
                    })
        })
    });
    let id = test.link(FIRST).unwrap().id;
    test.links.start(&[id], "best-video").unwrap();
    wait_until("it's in the queue", || test.queued("first").is_some());
    assert_eq!(
        test.queued("first")
            .unwrap()
            .password
            .as_ref()
            .map(Password::reveal),
        Some("pw"),
        "the one that opened it goes with it"
    );

    // A typed one that's wrong says so, without the list being tried again.
    test.unlock(SECOND, "typo").unwrap();
    test.wait_until_locked(SECOND, 4, true);
    assert_eq!(
        test.queue.passwords().past_count().unwrap(),
        0,
        "nothing is kept unless Save Past Passwords is on"
    );
}

#[test]
fn a_typed_password_that_opens_a_link_is_tried_on_its_sites_next_ones() {
    let test = Test::new();
    test.settings
        .update(|settings| settings.downloads.save_past_passwords = true)
        .unwrap();
    test.reader.lock_with(FIRST, "pw");
    test.reader.lock_with(SECOND, "pw");
    test.add(&[FIRST]);
    test.wait_until_locked(FIRST, 1, false);
    test.unlock(FIRST, "pw").unwrap();
    test.wait_until_read(FIRST);
    assert_eq!(test.queue.passwords().past_count().unwrap(), 1);

    test.add(&[SECOND]);
    test.wait_until_read(SECOND);
    assert_eq!(
        test.state(SECOND),
        Some(PendingState::Ready),
        "without asking"
    );
    assert_eq!(
        test.reader.passwords_given(SECOND),
        [None, Some("pw".to_owned())]
    );
}

const CHANNEL: &str = "https://www.youtube.com/@someone";
const PLAYLIST: &str = "https://www.youtube.com/playlist?list=PLsomething";
const ACCOUNT: &str = "https://x.com/NASA";
/// Another site's playlist, which only reading tells.
const ALBUM: &str = "https://soundcloud.com/someone/sets/an-album";

/// Each listing link answers as the reader refuses one.
fn answer_listings(test: &Test) {
    for link in [CHANNEL, PLAYLIST, ACCOUNT, ALBUM] {
        test.reader.answer(link, Err(PreviewError::Playlist));
    }
}

#[test]
fn a_channel_playlist_or_account_waits_to_be_picked_from_whatever_its_origin() {
    let test = Test::new();
    answer_listings(&test);
    test.download_right_away(true);
    test.copy(&[CHANNEL, ALBUM]);
    test.add(&[PLAYLIST]);
    from_files(&test, &[ACCOUNT]);
    for link in [CHANNEL, PLAYLIST, ACCOUNT, ALBUM] {
        test.wait_until_read(link);
        let pending = test.link(link).unwrap();
        assert_eq!(pending.state, PendingState::NeedsPicking, "{link}");
        assert_eq!(pending.error, None);
        assert!(!pending.start_when_read);
        assert!(!starts_with_all(&pending), "Start All leaves {link}");
    }
    assert_eq!(
        test.link(CHANNEL).unwrap().listing,
        Some(ListingKind::Channel)
    );
    assert_eq!(
        test.link(PLAYLIST).unwrap().listing,
        Some(ListingKind::Playlist)
    );
    assert_eq!(
        test.link(ACCOUNT).unwrap().listing,
        Some(ListingKind::Account)
    );
    assert_eq!(
        test.link(ALBUM).unwrap().listing,
        None,
        "only reading said so"
    );
    assert!(
        test.queue.items().is_empty(),
        "Download Right Away starts none"
    );
    let to_pick = lock(&test.listener.to_pick).clone();
    assert_eq!(to_pick.len(), 2, "only copied links are announced");
    assert!(to_pick.contains(&(CHANNEL.to_owned(), Some(ListingKind::Channel))));
    assert!(to_pick.contains(&(ALBUM.to_owned(), None)));
    assert!(lock(&test.listener.copied).is_empty());

    let ids: Vec<i64> = test.links.list().iter().map(|link| link.id).collect();
    assert_eq!(test.links.start_all("best-video").unwrap(), 0);
    test.links.start(&ids, "best-video").unwrap();
    assert_eq!(test.links.list().len(), 4, "Start leaves them waiting too");
    assert!(test.queue.items().is_empty());

    let reopened = test.reopen();
    assert_eq!(reopened.list(), test.links.list(), "kept through a restart");
    assert_eq!(test.reader.reads().len(), 4, "without being read again");
}

#[test]
fn a_listing_started_before_it_was_read_waits_to_be_picked_from() {
    let test = Test::new();
    answer_listings(&test);
    test.reader.hold(CHANNEL);
    test.add(&[CHANNEL]);
    let id = test.link(CHANNEL).unwrap().id;
    test.links.start(&[id], "best-video").unwrap();
    assert!(test.link(CHANNEL).unwrap().start_when_read);
    test.reader.release(CHANNEL);
    test.wait_until_read(CHANNEL);
    let pending = test.link(CHANNEL).unwrap();
    assert_eq!(pending.state, PendingState::NeedsPicking);
    assert!(!pending.start_when_read);
    assert!(test.queue.items().is_empty());
}

#[test]
fn a_pasted_listing_waits_to_be_picked_from_without_being_read() {
    let test = Test::new();
    let channel = test.links.add_to_pick(CHANNEL).unwrap();
    let album = test.links.add_to_pick(ALBUM).unwrap();
    assert_ne!(channel, album);
    let pending = test.link(CHANNEL).unwrap();
    assert_eq!(pending.id, channel);
    assert_eq!(pending.state, PendingState::NeedsPicking);
    assert_eq!(pending.listing, Some(ListingKind::Channel));
    assert_eq!(test.link(ALBUM).unwrap().listing, None);
    assert!(test.reader.reads().is_empty(), "nothing to read");

    assert_eq!(
        test.links.add_to_pick(CHANNEL).unwrap(),
        channel,
        "the same link again"
    );
    assert_eq!(
        test.links
            .add_to_pick("https://www.youtube.com/@someone/shorts")
            .unwrap(),
        channel,
        "another link to the same listing"
    );
    assert_eq!(test.links.list().len(), 2);
    let reopened = test.reopen();
    assert_eq!(reopened.list(), test.links.list(), "kept through a restart");
    assert!(test.links.add_to_pick("not a link").is_err());
}

#[test]
fn a_listing_here_already_by_its_address_waits_to_be_picked_from_when_pasted() {
    let test = Test::new();
    test.reader.answer(
        CHANNEL,
        Err(PreviewError::Network {
            detail: "offline".to_owned(),
        }),
    );
    test.add(&[CHANNEL]);
    test.wait_until_read(CHANNEL);
    let failed = test.link(CHANNEL).unwrap();
    assert_eq!(failed.state, PendingState::Failed);
    assert_eq!(test.links.add_to_pick(CHANNEL).unwrap(), failed.id);
    let pending = test.link(CHANNEL).unwrap();
    assert_eq!(pending.state, PendingState::NeedsPicking);
    assert_eq!(pending.error, None);
    assert_eq!(test.links.list().len(), 1);
}

#[test]
fn a_second_link_to_a_listing_here_already_leaves() {
    let test = Test::new();
    answer_listings(&test);
    let shorts = "https://www.youtube.com/@someone/shorts";
    let media = "https://twitter.com/NASA/media";
    test.reader.answer(shorts, Err(PreviewError::Playlist));
    test.reader.answer(media, Err(PreviewError::Playlist));
    test.copy(&[CHANNEL, ACCOUNT]);
    test.wait_until_read(CHANNEL);
    test.wait_until_read(ACCOUNT);
    test.copy(&[shorts]);
    test.add(&[media]);
    test.wait_until_gone(shorts);
    test.wait_until_gone(media);
    let links: Vec<String> = test
        .links
        .list()
        .into_iter()
        .map(|link| link.link)
        .collect();
    assert_eq!(links, [CHANNEL, ACCOUNT]);
}

#[test]
fn picking_from_a_listing_takes_it_out_of_pending() {
    let test = Test::new();
    answer_listings(&test);
    test.add(&[CHANNEL, FIRST, SECOND]);
    for link in [CHANNEL, FIRST, SECOND] {
        test.wait_until_read(link);
    }
    let channel = test.link(CHANNEL).unwrap().id;
    let first = test.link(FIRST).unwrap().id;
    let second = test.link(SECOND).unwrap().id;
    test.links.remove(&[second]).unwrap();

    test.links.picked(first).unwrap();
    assert!(
        test.link(FIRST).is_some(),
        "a link that doesn't need picking stays"
    );
    test.links.picked(channel).unwrap();
    assert!(test.link(CHANNEL).is_none());
    assert!(
        test.reopen().list().iter().all(|link| link.id != channel),
        "for good"
    );
    test.links.picked(channel).unwrap();

    assert_eq!(
        test.links.restore_removed().unwrap(),
        1,
        "Undo still puts back what was removed, not the listing"
    );
    let links: Vec<String> = test
        .links
        .list()
        .into_iter()
        .map(|link| link.link)
        .collect();
    assert_eq!(links, [FIRST, SECOND]);
}

#[test]
fn pause_everything_stops_the_clipboard_watcher_until_resumed_or_watch_clipboard_is_switched() {
    let test = Test::new();
    test.download_right_away(false);
    assert!(test.links.watching(), "Watch Clipboard is on");

    test.links.set_clipboard_paused(true).unwrap();
    assert!(!test.links.watching());
    assert!(test.settings.get().paused.clipboard, "saved at once");
    assert!(
        test.links.options().watch_clipboard,
        "Settings' switch stays as it was"
    );
    test.links.set_clipboard_paused(false).unwrap();
    assert!(test.links.watching());

    // Switching Watch Clipboard in Settings or the tray ends its pause.
    test.links.set_clipboard_paused(true).unwrap();
    let off = AddingSettings {
        watch_clipboard: false,
        ..test.links.options()
    };
    test.links.set_options(off).unwrap();
    assert!(!test.settings.get().paused.clipboard);
    test.links
        .set_options(AddingSettings {
            watch_clipboard: true,
            ..off
        })
        .unwrap();
    assert!(test.links.watching());
}

#[test]
fn saved_listings_survive_remove_undo_and_clean_up_when_picked_or_orphaned() {
    use crate::listing::{ListedItem, Listing, ListingKind};

    let test = Test::new();
    let ch1 = "https://www.youtube.com/@first/videos";
    let ch2 = "https://www.youtube.com/@second/videos";
    let id1 = test.links.add_to_pick(ch1).unwrap();
    let id2 = test.links.add_to_pick(ch2).unwrap();

    let listings = PendingListings::new(Arc::clone(&test.database));
    let sample = |url: &str, title: &str| Listing {
        kind: ListingKind::Channel,
        title: title.to_owned(),
        uploader: None,
        site_name: "youtube.com".to_owned(),
        url: url.to_owned(),
        thumbnail_url: None,
        total: Some(1),
        media_total: None,
        pace: None,
        newest_only: false,
        items: vec![ListedItem {
            video: test_video("youtube", "v1"),
            approximate_date: None,
            last_download: None,
            in_queue: false,
        }],
        more: None,
        also_read: Vec::new(),
        resolved_cookies: None,
    };
    listings
        .save(id1, &sample(ch1, "First Channel"), 100)
        .unwrap();
    listings
        .save(id2, &sample(ch2, "Second Channel"), 100)
        .unwrap();

    // Summary appears on PendingLink immediately and across restart.
    let reopened = test.reopen();
    assert_eq!(
        reopened
            .list()
            .iter()
            .find(|link| link.id == id1)
            .and_then(|link| link.saved_listing.as_ref())
            .map(|summary| summary.title.as_str()),
        Some("First Channel")
    );

    // Removing id1 keeps its saved listing while id1 sits in Undo, and Undo brings both back.
    test.links.remove(&[id1]).unwrap();
    assert!(listings.load(id1).unwrap().is_some());
    assert_eq!(test.links.restore_removed().unwrap(), 1);
    assert!(listings.load(id1).unwrap().is_some());

    // Picking id1 deletes its saved listing immediately.
    test.links.picked(id1).unwrap();
    assert_eq!(listings.load(id1).unwrap(), None);

    // Removing id2 and restarting without Undo prunes the orphan.
    test.links.remove(&[id2]).unwrap();
    assert!(listings.load(id2).unwrap().is_some());
    let after_restart = test.reopen();
    assert!(after_restart.list().is_empty());
    assert_eq!(listings.load(id2).unwrap(), None);
}

#[test]
fn set_rules_updates_eligible_links_persists_and_skips_ineligible() {
    let test = Test::new();
    let failed_link = "https://www.youtube.com/watch?v=failed";
    let locked_link = "https://mega.nz/#P!locked1";
    let in_queue_link = "https://www.youtube.com/watch?v=queued";
    let held_link = "https://www.youtube.com/watch?v=held";
    let pick_link = "https://www.youtube.com/@channel";

    test.reader.answer(
        failed_link,
        Err(PreviewError::Unavailable {
            detail: "gone".to_owned(),
        }),
    );
    test.reader.lock_with(locked_link, "secret");
    test.queue
        .add_in(
            video_at(in_queue_link),
            "best-video",
            false,
            None,
            None,
            None,
        )
        .unwrap();

    test.add(&[FIRST, failed_link, locked_link, in_queue_link]);
    test.wait_until_read(FIRST);
    test.wait_until_read(failed_link);
    test.wait_until_locked(locked_link, 1, false);
    test.wait_until_read(in_queue_link);

    test.reader.hold(held_link);
    test.add(&[held_link]);
    wait_until("held link is reading", || {
        test.state(held_link) == Some(PendingState::Reading)
    });
    let pick_id = test.links.add_to_pick(pick_link).unwrap();

    let first_id = test.link(FIRST).unwrap().id;
    let failed_id = test.link(failed_link).unwrap().id;
    let locked_id = test.link(locked_link).unwrap().id;
    let in_queue_id = test.link(in_queue_link).unwrap().id;
    let held_id = test.link(held_link).unwrap().id;

    test.links
        .set_folder(first_id, Some(r"D:\Custom".to_owned()))
        .unwrap();

    let updated = test
        .links
        .set_rules(
            &[
                first_id,
                failed_id,
                locked_id,
                in_queue_id,
                held_id,
                pick_id,
                999_999,
            ],
            Some("  rule-8 ".to_owned()),
        )
        .unwrap();
    assert_eq!(updated, 4, "skips NeedsPicking, inQueue, and unknown IDs");

    assert_eq!(
        test.link(FIRST).unwrap().folder.as_deref(),
        Some(r"D:\Custom"),
        "preserves custom folder"
    );

    // Clear with whitespace/None on failed_id only.
    assert_eq!(
        test.links
            .set_rules(&[failed_id], Some("   ".to_owned()))
            .unwrap(),
        1
    );

    // Release held link so it becomes Ready while retaining its rule.
    test.reader.release(held_link);
    test.wait_until_read(held_link);

    let reopened = test.reopen();
    let rule_of = |id: i64| {
        reopened
            .list()
            .into_iter()
            .find(|link| link.id == id)
            .and_then(|link| link.rule_id)
    };
    assert_eq!(rule_of(first_id).as_deref(), Some("rule-8"));
    assert_eq!(rule_of(locked_id).as_deref(), Some("rule-8"));
    assert_eq!(rule_of(held_id).as_deref(), Some("rule-8"));
    assert_eq!(rule_of(failed_id), None);
    assert_eq!(rule_of(in_queue_id), None);
    assert_eq!(rule_of(pick_id), None);

    // Starting the previously-held link passes the bulk-assigned rule into the queue.
    add_rule(
        &test,
        "matches nothing",
        rules::FolderRule {
            id: "rule-8".to_owned(),
            folder: r"D:\PickedRule".to_owned(),
            preset_id: Some("best-audio".to_owned()),
            ..no_actions()
        },
    );
    test.links.start(&[held_id], "1080p-mp4").unwrap();
    let queued = test.queued("held").unwrap();
    assert_eq!(queued.rule_id.as_deref(), Some("rule-8"));
    assert_eq!(queued.folder, r"D:\PickedRule");
}

#[test]
fn set_folders_updates_eligible_links_resolves_relative_and_persists() {
    let test = Test::new();
    let in_queue_link = "https://www.youtube.com/watch?v=queued_f";
    let held_link = "https://www.youtube.com/watch?v=held_f";
    let pick_link = "https://www.youtube.com/@channel_f";

    test.queue
        .add_in(
            video_at(in_queue_link),
            "best-video",
            false,
            None,
            None,
            None,
        )
        .unwrap();
    test.add(&[FIRST, in_queue_link]);
    test.wait_until_read(FIRST);
    test.wait_until_read(in_queue_link);

    test.reader.hold(held_link);
    test.add(&[held_link]);
    wait_until("held link is reading", || {
        test.state(held_link) == Some(PendingState::Reading)
    });
    let pick_id = test.links.add_to_pick(pick_link).unwrap();

    let first_id = test.link(FIRST).unwrap().id;
    let in_queue_id = test.link(in_queue_link).unwrap().id;
    let held_id = test.link(held_link).unwrap().id;

    let updated = test
        .links
        .set_folders(
            &[first_id, held_id, in_queue_id, pick_id],
            Some("Subfolder".to_owned()),
        )
        .unwrap();
    assert_eq!(updated, 2);

    let expected_folder = test
        .settings
        .get()
        .downloads
        .resolved_folder()
        .join("Subfolder")
        .display()
        .to_string();

    test.reader.release(held_link);
    test.wait_until_read(held_link);

    let reopened = test.reopen();
    let folder_of = |id: i64| {
        reopened
            .list()
            .into_iter()
            .find(|link| link.id == id)
            .and_then(|link| link.folder)
    };
    assert_eq!(
        folder_of(first_id).as_deref(),
        Some(expected_folder.as_str())
    );
    assert_eq!(
        folder_of(held_id).as_deref(),
        Some(expected_folder.as_str())
    );
    assert_eq!(folder_of(in_queue_id), None);
    assert_eq!(folder_of(pick_id), None);

    // Clear first_id back to usual folder; keep held_id and start it.
    assert_eq!(test.links.set_folders(&[first_id], None).unwrap(), 1);
    assert_eq!(test.link(FIRST).unwrap().folder, None);

    test.links.start(&[held_id], "best-video").unwrap();
    let queued = test.queued("held_f").unwrap();
    assert_eq!(
        (queued.folder.as_str(), queued.folder_chosen),
        (expected_folder.as_str(), true)
    );
}

#[test]
fn set_presets_updates_only_eligible_read_videos_and_persists() {
    let test = Test::new();
    let post = "https://www.instagram.com/p/PostBulk/";
    let shared = "https://mega.nz/folder/SharedBulk";
    let failed_link = "https://www.youtube.com/watch?v=failed_p";
    let locked_link = "https://mega.nz/#P!locked_p";
    let in_queue_link = "https://www.youtube.com/watch?v=queued_p";
    let held_link = "https://www.youtube.com/watch?v=held_p";
    let pick_link = "https://www.youtube.com/@channel_p";

    test.reader.answer(
        failed_link,
        Err(PreviewError::Unavailable {
            detail: "gone".to_owned(),
        }),
    );
    test.reader.lock_with(locked_link, "secret");
    test.queue
        .add_in(
            video_at(in_queue_link),
            "best-video",
            false,
            None,
            None,
            None,
        )
        .unwrap();

    test.add(&[
        FIRST,
        SECOND,
        post,
        shared,
        failed_link,
        locked_link,
        in_queue_link,
    ]);
    for link in [FIRST, SECOND, post, shared, failed_link, in_queue_link] {
        test.wait_until_read(link);
    }
    test.wait_until_locked(locked_link, 1, false);

    test.reader.hold(held_link);
    test.add(&[held_link]);
    wait_until("held link is reading", || {
        test.state(held_link) == Some(PendingState::Reading)
    });
    let pick_id = test.links.add_to_pick(pick_link).unwrap();

    let all_ids: Vec<i64> = test.links.list().iter().map(|link| link.id).collect();
    assert!(all_ids.contains(&pick_id));

    let updated = test
        .links
        .set_presets(&all_ids, Some("best-audio".to_owned()))
        .unwrap();
    assert_eq!(updated, 2, "only FIRST and SECOND are eligible read videos");

    test.reader.release(held_link);
    test.wait_until_read(held_link);

    let reopened = test.reopen();
    let preset_of = |url: &str| {
        reopened
            .list()
            .into_iter()
            .find(|link| link.link == url)
            .and_then(|link| link.preset_id)
    };
    assert_eq!(preset_of(FIRST).as_deref(), Some("best-audio"));
    assert_eq!(preset_of(SECOND).as_deref(), Some("best-audio"));
    assert_eq!(preset_of(post), None);
    assert_eq!(preset_of(shared), None);
    assert_eq!(preset_of(failed_link), None);
    assert_eq!(preset_of(locked_link), None);
    assert_eq!(preset_of(in_queue_link), None);
    assert_eq!(preset_of(held_link), None);
    assert_eq!(preset_of(pick_link), None);

    // Clear presets back to default.
    let first_id = test.link(FIRST).unwrap().id;
    let second_id = test.link(SECOND).unwrap().id;
    assert_eq!(
        test.links
            .set_presets(&[first_id, second_id], None)
            .unwrap(),
        2
    );
    assert_eq!(test.link(FIRST).unwrap().preset_id, None);
    assert_eq!(test.link(SECOND).unwrap().preset_id, None);
}

#[test]
fn bulk_updates_emit_a_single_change_notice_and_skip_noop_notices() {
    let test = Test::new();
    let pick_link = "https://www.youtube.com/@channel_n";
    test.add(&[FIRST, SECOND, THIRD]);
    for link in [FIRST, SECOND, THIRD] {
        test.wait_until_read(link);
    }
    let pick_id = test.links.add_to_pick(pick_link).unwrap();

    // Wait past any deferred 250ms change_gap flush and its cooldown before resetting the counter.
    thread::sleep(Duration::from_millis(600));
    test.listener.changes.store(0, Ordering::SeqCst);

    let ids: Vec<i64> = [FIRST, SECOND, THIRD]
        .iter()
        .map(|link| test.link(link).unwrap().id)
        .collect();
    assert_eq!(
        test.links
            .set_rules(&ids, Some("rule-1".to_owned()))
            .unwrap(),
        3
    );
    assert_eq!(test.listener.changes.load(Ordering::SeqCst), 1);

    // Updating only ineligible or missing IDs emits 0 notices.
    assert_eq!(
        test.links
            .set_rules(&[pick_id, 999_999], Some("rule-1".to_owned()))
            .unwrap(),
        0
    );
    thread::sleep(Duration::from_millis(300));
    assert_eq!(test.listener.changes.load(Ordering::SeqCst), 1);
}

fn test_video(site: &str, id: &str) -> VideoInfo {
    VideoInfo {
        site: site.to_owned(),
        site_name: format!("{site}.com"),
        video_id: id.to_owned(),
        url: format!("https://{site}.com/watch?v={id}"),
        title: format!("Video {id}"),
        uploader: None,
        account: None,
        duration_seconds: None,
        upload_date: None,
        thumbnail_url: None,
        best_height: None,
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

#[test]
fn links_from_different_sites_are_read_concurrently() {
    let test = Test::new();
    let yt = FIRST;
    let ig = "https://www.instagram.com/p/One/";
    test.reader.hold(yt);
    test.reader.hold(ig);

    test.add(&[yt, ig]);
    wait_until("both different-site links enter Reading together", || {
        test.state(yt) == Some(PendingState::Reading)
            && test.state(ig) == Some(PendingState::Reading)
    });

    test.reader.release(yt);
    test.reader.release(ig);
    test.wait_until_read(yt);
    test.wait_until_read(ig);
    assert_eq!(test.state(yt), Some(PendingState::Ready));
    assert_eq!(test.state(ig), Some(PendingState::Ready));
}

#[test]
fn links_from_the_same_site_read_one_at_a_time() {
    let test = Test::new();
    test.settings
        .update(|settings| settings.downloads.at_once = 4)
        .unwrap();
    let yt_short = "https://youtu.be/second";
    let ig1 = "https://www.instagram.com/p/One/";
    let ig2 = "https://www.instagram.com/p/Two/";
    test.reader.hold(FIRST);
    test.reader.hold(ig1);

    test.add(&[FIRST, yt_short, ig1, ig2]);
    wait_until("first link of each site reads while second waits", || {
        test.state(FIRST) == Some(PendingState::Reading)
            && test.state(ig1) == Some(PendingState::Reading)
    });
    thread::sleep(Duration::from_millis(50));
    assert_eq!(test.state(yt_short), Some(PendingState::Waiting));
    assert_eq!(test.state(ig2), Some(PendingState::Waiting));

    test.reader.release(FIRST);
    test.reader.release(ig1);
    for link in [FIRST, yt_short, ig1, ig2] {
        test.wait_until_read(link);
    }
    assert_eq!(test.state(yt_short), Some(PendingState::Ready));
    assert_eq!(test.state(ig2), Some(PendingState::Ready));
}

#[test]
fn concurrent_reads_follow_downloads_at_once_and_cap_unlimited() {
    let test = Test::new();
    let links = [
        "https://site1.example/v1",
        "https://site2.example/v2",
        "https://site3.example/v3",
    ];
    for link in links {
        test.reader.hold(link);
    }
    test.add(&links);
    wait_until("first two sites read with at_once = 2", || {
        test.state(links[0]) == Some(PendingState::Reading)
            && test.state(links[1]) == Some(PendingState::Reading)
    });
    thread::sleep(Duration::from_millis(50));
    assert_eq!(test.state(links[2]), Some(PendingState::Waiting));

    test.settings
        .update(|settings| settings.downloads.at_once = 3)
        .unwrap();
    test.links.wake_reader();
    wait_until("third site enters Reading after at_once increases", || {
        test.state(links[2]) == Some(PendingState::Reading)
    });
    for link in links {
        test.reader.release(link);
        test.wait_until_read(link);
    }

    // With Unlimited (NO_LIMIT), concurrent reads still honor MAX_AT_ONCE so huge lists stay bounded.
    test.settings
        .update(|settings| settings.downloads.at_once = crate::settings::NO_LIMIT)
        .unwrap();
    let many: Vec<String> = (1..=12)
        .map(|n| format!("https://domain{n}.example/d{n}"))
        .collect();
    let many_refs: Vec<&str> = many.iter().map(String::as_str).collect();
    for link in &many_refs {
        test.reader.hold(link);
    }
    test.add(&many_refs);
    wait_until("MAX_AT_ONCE distinct sites start reading", || {
        many_refs
            .iter()
            .filter(|link| test.state(link) == Some(PendingState::Reading))
            .count()
            == crate::downloads::MAX_AT_ONCE as usize
    });
    thread::sleep(Duration::from_millis(50));
    assert_eq!(
        many_refs
            .iter()
            .filter(|link| test.state(link) == Some(PendingState::Waiting))
            .count(),
        12 - crate::downloads::MAX_AT_ONCE as usize
    );

    for link in &many_refs {
        test.reader.release(link);
        test.wait_until_read(link);
    }
}

#[test]
fn removing_one_concurrently_reading_link_cancels_only_it_and_frees_its_slot() {
    let test = Test::new();
    let yt = FIRST;
    let ig = "https://www.instagram.com/p/One/";
    let mega = "https://mega.nz/folder/Folder1";
    test.reader.hold(yt);
    test.reader.hold(ig);
    test.reader.hold(mega);

    test.add(&[yt, ig, mega]);
    wait_until("first two sites read while third waits", || {
        test.state(yt) == Some(PendingState::Reading)
            && test.state(ig) == Some(PendingState::Reading)
            && test.state(mega) == Some(PendingState::Waiting)
    });

    let yt_id = test.link(yt).unwrap().id;
    test.links.remove(&[yt_id]).unwrap();
    wait_until(
        "third site fills freed slot while second stays reading",
        || test.state(mega) == Some(PendingState::Reading),
    );
    assert!(test.link(yt).is_none());
    assert_eq!(test.state(ig), Some(PendingState::Reading));

    test.reader.release(ig);
    test.reader.release(mega);
    test.wait_until_read(ig);
    test.wait_until_read(mega);
    assert_eq!(test.state(ig), Some(PendingState::Ready));
    assert_eq!(test.state(mega), Some(PendingState::Ready));
}

#[test]
fn same_video_read_concurrently_from_different_sites_is_kept_once() {
    let test = Test::new();
    let short = "https://bit.ly/samevid";
    test.reader.answer(short, Ok(fetched(video_at(FIRST))));
    test.reader.hold(FIRST);
    test.reader.hold(short);

    test.add(&[FIRST, short]);
    wait_until("both links read concurrently before finishing", || {
        test.state(FIRST) == Some(PendingState::Reading)
            && test.state(short) == Some(PendingState::Reading)
    });

    test.reader.release(FIRST);
    test.reader.release(short);
    wait_until("both readers finished", || {
        test.reader.reads().len() == 2
            && test
                .links
                .list()
                .iter()
                .all(|link| link.state == PendingState::Ready)
            && test.links.list().len() == 1
    });
    assert_eq!(test.links.list().len(), 1);
}

#[test]
fn pending_rename_validates_persists_and_forwards_to_queue() {
    let test = Test::new();
    let pick_link = "https://www.youtube.com/@pick_rename";
    let pick_id = test.links.add_to_pick(pick_link).unwrap();

    // NeedsPicking cannot be renamed directly.
    assert!(matches!(
        test.links.rename(pick_id, Some("Invalid".to_owned())),
        Err(DownloadError::WrongState)
    ));

    test.add(&[FIRST]);
    test.wait_until_read(FIRST);
    let first_id = test.link(FIRST).unwrap().id;

    // Validation rejects forbidden Windows characters.
    assert!(matches!(
        test.links.rename(first_id, Some("Bad:Name".to_owned())),
        Err(DownloadError::InvalidName { .. })
    ));

    test.links
        .rename(first_id, Some("Custom Pending Stem".to_owned()))
        .unwrap();
    let reopened = test.reopen();
    let link = reopened
        .list()
        .into_iter()
        .find(|l| l.id == first_id)
        .unwrap();
    assert_eq!(link.custom_name.as_deref(), Some("Custom Pending Stem"));
    assert_eq!(
        link.preview.as_ref().unwrap().video.title,
        "Custom Pending Stem"
    );

    reopened.start(&[first_id], "best-video").unwrap();
    let queued = test.queued("first").unwrap();
    assert_eq!(queued.custom_name.as_deref(), Some("Custom Pending Stem"));
    assert_eq!(queued.video.title, "Custom Pending Stem");
    let job = test
        .queue
        .items()
        .into_iter()
        .find(|i| i.id == queued.id)
        .unwrap();
    assert_eq!(job.custom_name.as_deref(), Some("Custom Pending Stem"));
}

#[test]
fn browser_duplicate_lands_in_pending_skips_start_all_and_deduplicates() {
    use crate::browser::{Offer, OfferVia, SentHeader};
    use crate::downloads::TakenDirect;

    let test = Test::new();
    let page = "https://example.com/mods/123?ref=tab";
    let mut past = video_at(page);
    past.site = "nexusmods".to_owned();
    past.site_name = "nexusmods.com".to_owned();
    past.title = "ModPack.zip".to_owned();
    test.history
        .record(
            &past,
            &NewDownload {
                preset: String::new(),
                file_path: r"C:\previous\ModPack.zip".to_owned(),
                files: Vec::new(),
                file_size: Some(128),
                format: None,
                downloaded_at: 777,
                origin: Default::default(),
                kind: DownloadKind::File,
                share_paths: Vec::new(),
                rule_details: Default::default(),
            },
        )
        .unwrap();

    let offer = Offer {
        id: "dup-1".to_owned(),
        via: OfferVia::Headers,
        url: "https://cdn.example.com/ModPack.zip?token=one".to_owned(),
        first_url: Some(page.to_owned()),
        page: Some(page.to_owned()),
        name: "ModPack.zip".to_owned(),
        size: Some(128),
        kind: "application/zip".to_owned(),
        why: "attachment".to_owned(),
        frame: None,
        store_id: None,
        path: None,
        download_id: None,
        skip_duplicate: false,
        headers: vec![SentHeader {
            name: "Cookie".to_owned(),
            value: "session=alpha".to_owned(),
        }],
    };
    let id = test
        .links
        .add_browser_duplicate(TakenDirect {
            offer: offer.clone(),
            browser: Some("Zen".to_owned()),
            size: 128,
            response: None,
        })
        .unwrap();

    let listed = test.links.list();
    assert_eq!(listed.len(), 1);
    let link = &listed[0];
    assert_eq!(link.id, id);
    assert_eq!(link.state, PendingState::Ready);
    let preview = link.preview.as_ref().unwrap();
    assert_eq!(preview.last_download.as_ref().unwrap().downloaded_at, 777);
    assert!(
        preview
            .video
            .direct
            .as_ref()
            .is_some_and(|d| d.from_browser)
    );
    assert!(!starts_with_all(link));
    assert_eq!(test.links.start_all("best-video").unwrap(), 0);
    assert!(test.queue.items().is_empty());

    // User customizes destination & name in Pending, then triggers the same download again.
    let custom_folder = test._folder.path().join("Mods").display().to_string();
    test.links
        .set_folder(id, Some(custom_folder.clone()))
        .unwrap();
    test.links
        .rename(id, Some("RenamedPack".to_owned()))
        .unwrap();
    let updated_id = test
        .links
        .add_browser_duplicate(TakenDirect {
            offer: Offer {
                id: "dup-2".to_owned(),
                url: "https://cdn.example.com/ModPack.zip?token=two".to_owned(),
                headers: vec![SentHeader {
                    name: "Cookie".to_owned(),
                    value: "session=beta".to_owned(),
                }],
                ..offer
            },
            browser: Some("Zen".to_owned()),
            size: 128,
            response: None,
        })
        .unwrap();
    assert_eq!(updated_id, id);
    let after = test.links.list();
    assert_eq!(after.len(), 1);
    assert_eq!(
        after[0].link,
        "https://cdn.example.com/ModPack.zip?token=two"
    );
    assert_eq!(after[0].folder.as_deref(), Some(custom_folder.as_str()));
    assert_eq!(after[0].custom_name.as_deref(), Some("RenamedPack"));
    assert_eq!(
        after[0]
            .preview
            .as_ref()
            .unwrap()
            .last_download
            .as_ref()
            .unwrap()
            .downloaded_at,
        777
    );
}

#[test]
fn browser_duplicate_dispatches_to_direct_runner_across_restart_and_cookie_fallback() {
    use crate::browser::{Offer, OfferVia, SentHeader};
    use crate::downloads::{BrowserCookies, QueueState, TakenDirect, ToolRunner};
    use crate::hosts::test_server::{Reply, TestServer};

    struct StubCookies(Option<String>);
    impl BrowserCookies for StubCookies {
        fn cookies_for(
            &self,
            _url: &str,
            _store_id: Option<&str>,
            _browser: Option<&str>,
        ) -> Option<String> {
            self.0.clone()
        }
    }

    let payload = b"direct-duplicate-bytes".to_vec();
    let served = payload.clone();
    let server = TestServer::start(move |request| {
        if request.path.contains("expired=1") {
            return Reply::new(410, "Gone");
        }
        match request.header("cookie") {
            Some("secret=in-memory") | Some("secret=fresh-cookie") => {
                Reply::new(200, served.clone()).with("Content-Type", "application/octet-stream")
            }
            _ => Reply::new(403, "Sign in").with("Content-Type", "text/html"),
        }
    });

    let test = Test::with_runner(PauseRange { min: 0, max: 0 }, Arc::new(ToolRunner));
    let page = "https://files.example.org/releases/1";
    let file_name = "ReleasePack.bin";
    let mut past = video_at(page);
    past.title = file_name.to_owned();
    test.history
        .record(
            &past,
            &NewDownload {
                preset: String::new(),
                file_path: r"C:\old\ReleasePack.bin".to_owned(),
                files: Vec::new(),
                file_size: Some(payload.len() as i64),
                format: None,
                downloaded_at: 888,
                origin: Default::default(),
                kind: DownloadKind::File,
                share_paths: Vec::new(),
                rule_details: Default::default(),
            },
        )
        .unwrap();

    // 1. In-session Download Again uses cached headers and honors Pending folder & custom name.
    let offer = Offer {
        id: "o-live".to_owned(),
        via: OfferVia::Headers,
        url: server.url("/ReleasePack.bin?live=1"),
        first_url: Some(page.to_owned()),
        page: Some(page.to_owned()),
        name: file_name.to_owned(),
        size: Some(payload.len() as u64),
        kind: "application/octet-stream".to_owned(),
        why: "attachment".to_owned(),
        frame: None,
        store_id: None,
        path: None,
        download_id: None,
        skip_duplicate: false,
        headers: vec![SentHeader {
            name: "Cookie".to_owned(),
            value: "secret=in-memory".to_owned(),
        }],
    };
    let live_id = test
        .links
        .add_browser_duplicate(TakenDirect {
            offer: offer.clone(),
            browser: Some("Zen".to_owned()),
            size: payload.len() as u64,
            response: None,
        })
        .unwrap();
    let picked_folder = test._folder.path().join("PickedDirect");
    test.links
        .set_folder(live_id, Some(picked_folder.display().to_string()))
        .unwrap();
    test.links
        .rename(live_id, Some("PickedArchive".to_owned()))
        .unwrap();
    test.links.start(&[live_id], "best-video").unwrap();
    wait_until("direct duplicate settles with cached headers", || {
        test.queue.items().iter().any(|item| {
            item.direct.is_some()
                && !matches!(item.state, QueueState::Waiting | QueueState::Running)
        })
    });
    let live_item = test
        .queue
        .items()
        .into_iter()
        .find(|i| i.direct.is_some())
        .unwrap();
    assert_eq!(
        live_item.state,
        QueueState::Done,
        "error={:?}, hold={:?}",
        live_item.error,
        live_item.hold
    );
    let expected_file = picked_folder.join("PickedArchive.bin");
    assert_eq!(std::fs::read(&expected_file).unwrap(), payload);

    // 2. Across restart: DirectFile persists in SQLite without cookies/headers, last_download still matches,
    //    and Download Again falls back to extension getCookies.
    let mut past_restart = video_at(page);
    past_restart.video_id = "past-restart".to_owned();
    past_restart.title = "RestartPack.bin".to_owned();
    test.history
        .record(
            &past_restart,
            &NewDownload {
                preset: String::new(),
                file_path: r"C:\old\RestartPack.bin".to_owned(),
                files: Vec::new(),
                file_size: Some(payload.len() as i64),
                format: None,
                downloaded_at: 889,
                origin: Default::default(),
                kind: DownloadKind::File,
                share_paths: Vec::new(),
                rule_details: Default::default(),
            },
        )
        .unwrap();
    let after_restart_id = test
        .links
        .add_browser_duplicate(TakenDirect {
            offer: Offer {
                id: "o-restart".to_owned(),
                url: server.url("/RestartPack.bin?restarted=1"),
                name: "RestartPack.bin".to_owned(),
                headers: vec![SentHeader {
                    name: "Cookie".to_owned(),
                    value: "secret=never-saved".to_owned(),
                }],
                ..offer.clone()
            },
            browser: Some("Zen".to_owned()),
            size: payload.len() as u64,
            response: None,
        })
        .unwrap();
    let stored_direct: String = test
        .database
        .lock()
        .query_row(
            "SELECT direct FROM pending_links WHERE id = ?1",
            [after_restart_id],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!stored_direct.contains("never-saved"), "{stored_direct}");

    let reopened = test.reopen();
    let persisted = reopened
        .list()
        .into_iter()
        .find(|l| l.id == after_restart_id)
        .unwrap();
    assert_eq!(persisted.state, PendingState::Ready);
    assert_eq!(
        persisted
            .preview
            .as_ref()
            .unwrap()
            .last_download
            .as_ref()
            .unwrap()
            .downloaded_at,
        889
    );

    let cookies: Arc<dyn BrowserCookies> =
        Arc::new(StubCookies(Some("secret=fresh-cookie".to_owned())));
    test.queue.set_browser_cookies(Arc::downgrade(&cookies));
    reopened.start(&[after_restart_id], "best-video").unwrap();
    wait_until("direct duplicate finishes with cookie fallback", || {
        test.queue
            .items()
            .iter()
            .filter(|item| item.state == QueueState::Done)
            .count()
            == 2
    });

    // 3. Expired URL fails cleanly with DirectLinkExpired carrying the source webpage.
    let expired_id = reopened
        .add_browser_duplicate(TakenDirect {
            offer: Offer {
                id: "o-expired".to_owned(),
                url: server.url("/ExpiredPack.bin?expired=1"),
                name: "ExpiredPack.bin".to_owned(),
                headers: Vec::new(),
                ..offer
            },
            browser: Some("Zen".to_owned()),
            size: payload.len() as u64,
            response: None,
        })
        .unwrap();
    reopened.start(&[expired_id], "best-video").unwrap();
    wait_until("expired direct link fails cleanly", || {
        test.queue.items().iter().any(|item| {
            matches!(
                item.error,
                Some(DownloadError::DirectLinkExpired { ref page, .. }) if page == "https://files.example.org/releases/1"
            )
        })
    });
}

fn sample_listing(link: &str) -> Listing {
    let kind = listing::listing_link(link)
        .map(|parsed| parsed.kind)
        .unwrap_or(ListingKind::Channel);
    let label = link
        .trim_end_matches('/')
        .rsplit(['/', '=', '@'])
        .next()
        .filter(|part| !part.is_empty())
        .unwrap_or("Profile")
        .to_owned();
    let item = |suffix: &str| ListedItem {
        video: video_at(&format!("https://www.youtube.com/watch?v={label}_{suffix}")),
        approximate_date: None,
        last_download: None,
        in_queue: false,
    };
    let items = vec![item("1"), item("2")];
    Listing {
        kind,
        title: label,
        uploader: None,
        site_name: "youtube.com".to_owned(),
        url: link.to_owned(),
        thumbnail_url: None,
        total: Some(2),
        media_total: None,
        pace: None,
        newest_only: true,
        items,
        more: None,
        also_read: Vec::new(),
        resolved_cookies: None,
    }
}

#[test]
fn manual_prefetch_saves_listing_persists_across_restart_and_refreshes() {
    let test = Test::new();
    let profile = "https://www.youtube.com/@NASA";
    let id = test.links.add_to_pick(profile).unwrap();

    assert!(test.link(profile).unwrap().saved_listing.is_none());
    assert_eq!(test.links.prefetch(&[id], false), 1);

    wait_until("initial profile pre-fetch saves summary", || {
        test.link(profile).is_some_and(|pending| {
            pending.prefetch_state.is_none()
                && pending
                    .saved_listing
                    .as_ref()
                    .is_some_and(|saved| saved.title == "NASA" && saved.item_count == 2)
        })
    });
    assert_eq!(test.reader.listing_reads(), vec![profile.to_owned()]);

    // Pre-fetch without force_refresh skips already-saved profiles.
    assert_eq!(test.links.prefetch(&[id], false), 0);
    assert_eq!(test.reader.listing_reads().len(), 1);

    // Saved listing survives a restart without another listing read.
    let reopened = test.reopen();
    let persisted = reopened
        .list()
        .into_iter()
        .find(|pending| pending.id == id)
        .unwrap();
    let saved = persisted.saved_listing.unwrap();
    assert_eq!(saved.title, "NASA");
    assert_eq!(saved.item_count, 2);
    assert_eq!(test.reader.listing_reads().len(), 1);

    // Re-Fetch (`force_refresh = true`) merges newer items ahead of existing ones.
    let mut updated = sample_listing(profile);
    updated.items = vec![
        ListedItem {
            video: video_at("https://www.youtube.com/watch?v=NASA_newest"),
            approximate_date: None,
            last_download: None,
            in_queue: false,
        },
        ListedItem {
            video: video_at("https://www.youtube.com/watch?v=NASA_1"),
            approximate_date: None,
            last_download: None,
            in_queue: false,
        },
    ];
    test.reader.answer_listing(profile, Ok(updated));
    assert_eq!(reopened.prefetch(&[id], true), 1);

    wait_until("re-fetch merges newer item", || {
        reopened.list().into_iter().any(|pending| {
            pending.id == id
                && pending.prefetch_state.is_none()
                && pending
                    .saved_listing
                    .as_ref()
                    .is_some_and(|summary| summary.item_count == 3)
        })
    });
    assert_eq!(test.reader.listing_reads().len(), 2);

    // Calling cancel_prefetch after pre-fetching already finished is a safe no-op that preserves saved_listing.
    reopened.cancel_prefetch(&[id]);
    let after_cancel = reopened
        .list()
        .into_iter()
        .find(|pending| pending.id == id)
        .unwrap();
    assert!(after_cancel.prefetch_state.is_none());
    assert_eq!(
        after_cancel
            .saved_listing
            .as_ref()
            .map(|summary| summary.item_count),
        Some(3)
    );
}

#[test]
fn prefetch_cancel_and_error_do_not_leave_needs_picking() {
    let test = Test::new();
    let profile = "https://www.youtube.com/@HeldChannel";
    test.reader.hold(profile);
    let id = test.links.add_to_pick(profile).unwrap();

    assert_eq!(test.links.prefetch(&[id], false), 1);
    wait_until("pre-fetch enters Fetching", || {
        test.link(profile)
            .is_some_and(|pending| pending.prefetch_state == Some(PrefetchState::Fetching))
    });

    let changes_before_cancel = test.listener.changes.load(Ordering::SeqCst);
    test.links.cancel_prefetch(&[id]);
    test.reader.release(profile);

    wait_until("cancelled pre-fetch clears state and notifies UI", || {
        test.listener.changes.load(Ordering::SeqCst) > changes_before_cancel
            && test.link(profile).is_some_and(|pending| {
                pending.state == PendingState::NeedsPicking
                    && pending.prefetch_state.is_none()
                    && pending.saved_listing.is_none()
            })
    });

    // Failure records non-blocking prefetch_error without moving away from NeedsPicking.
    test.reader.answer_listing(
        profile,
        Err(PreviewError::Unavailable {
            detail: "gone".to_owned(),
        }),
    );
    assert_eq!(test.links.prefetch(&[id], false), 1);
    wait_until("failed pre-fetch records non-blocking error", || {
        test.link(profile).is_some_and(|pending| {
            pending.state == PendingState::NeedsPicking
                && pending.prefetch_state.is_none()
                && matches!(
                    pending.prefetch_error,
                    Some(PreviewError::Unavailable { .. })
                )
        })
    });
}

#[test]
fn prefetch_retries_after_429_and_exposes_hold() {
    let test = Test::new();
    let profile = "https://www.youtube.com/@RateLimited";
    test.reader.answer_listing(
        profile,
        Err(PreviewError::TooManyRequests {
            detail: "429".to_owned(),
            site: None,
            until: None,
        }),
    );
    let id = test.links.add_to_pick(profile).unwrap();

    assert_eq!(test.links.prefetch(&[id], false), 1);
    wait_until("429 re-queues pre-fetch with site cooldown hold", || {
        test.reader
            .listing_reads()
            .iter()
            .any(|read| read == profile)
            && test.link(profile).is_some_and(|pending| {
                pending.state == PendingState::NeedsPicking
                    && pending.prefetch_state == Some(PrefetchState::Queued)
                    && pending.hold.is_some()
                    && pending.prefetch_error.is_none()
            })
    });
}

#[test]
fn auto_prefetch_is_opt_in_forward_only_and_respects_pause_everything() {
    let test = Test::new();
    assert!(!test.links.options().prefetch_profiles);

    // With setting off, NeedsPicking profiles are never auto-prefetched.
    let existing_before = "https://www.youtube.com/@BeforeSetting";
    test.links.add_to_pick(existing_before).unwrap();
    thread::sleep(Duration::from_millis(60));
    assert!(test.reader.listing_reads().is_empty());

    // Turning the option on is forward-only: earlier profiles stay untouched.
    let mut options = test.links.options();
    options.prefetch_profiles = true;
    test.links.set_options(options).unwrap();
    thread::sleep(Duration::from_millis(60));
    assert!(test.reader.listing_reads().is_empty());
    assert!(test.link(existing_before).unwrap().saved_listing.is_none());

    // Newly added NeedsPicking links via add_to_pick, manual add (Playlist), and copied link auto-prefetch.
    let added_pick = "https://www.youtube.com/@AddedDirect";
    let added_playlist = "https://www.youtube.com/playlist?list=PLautoAdded";
    let copied_playlist = "https://www.youtube.com/playlist?list=PLautoCopied";
    test.reader
        .answer(added_playlist, Err(PreviewError::Playlist));
    test.reader
        .answer(copied_playlist, Err(PreviewError::Playlist));

    test.links.add_to_pick(added_pick).unwrap();
    test.add(&[added_playlist]);
    test.copy(&[copied_playlist]);

    wait_until("new NeedsPicking entries auto-prefetch", || {
        [added_pick, added_playlist, copied_playlist]
            .iter()
            .all(|link| {
                test.link(link).is_some_and(|pending| {
                    pending.state == PendingState::NeedsPicking
                        && pending.saved_listing.is_some()
                        && pending.prefetch_state.is_none()
                })
            })
    });
    assert!(test.link(existing_before).unwrap().saved_listing.is_none());

    // Pause Everything holds new automatic pre-fetches as Queued, while manual Pre-Fetch still runs.
    test.settings
        .update(|settings| settings.paused.downloads = true)
        .unwrap();
    let paused_manual_promote = "https://www.youtube.com/@PausedThenManual";
    let paused_auto = "https://www.youtube.com/@PausedThenResumed";
    let manual_id = test.links.add_to_pick(paused_manual_promote).unwrap();
    test.links.add_to_pick(paused_auto).unwrap();

    thread::sleep(Duration::from_millis(60));
    assert_eq!(
        test.link(paused_manual_promote).unwrap().prefetch_state,
        Some(PrefetchState::Queued)
    );
    assert_eq!(
        test.link(paused_auto).unwrap().prefetch_state,
        Some(PrefetchState::Queued)
    );
    assert!(
        !test
            .reader
            .listing_reads()
            .iter()
            .any(|link| link == paused_manual_promote || link == paused_auto)
    );

    // Manual Pre-Fetch promotes the queued auto job past Pause Everything.
    assert_eq!(test.links.prefetch(&[manual_id], false), 1);
    wait_until("manual Pre-Fetch runs even while downloads paused", || {
        test.link(paused_manual_promote)
            .is_some_and(|pending| pending.saved_listing.is_some())
    });
    assert_eq!(
        test.link(paused_auto).unwrap().prefetch_state,
        Some(PrefetchState::Queued)
    );

    // Resuming downloads wakes and runs the remaining paused auto pre-fetch.
    test.settings
        .update(|settings| settings.paused.downloads = false)
        .unwrap();
    test.links.wake_reader();
    wait_until("resumed auto pre-fetch finishes", || {
        test.link(paused_auto).is_some_and(|pending| {
            pending.saved_listing.is_some() && pending.prefetch_state.is_none()
        })
    });
}

#[test]
fn browser_detected_streams_route_through_pending_rules_history_and_queue() {
    use crate::browser::{BrowserStream, SentHeader, SentLinkOutcome, StreamKind};
    use crate::downloads::{BrowserCookies, JobOutcome, JobSpec, QueueState, ToolRunner};
    use crate::rules::{
        ConditionJoin, FolderRule, MissingValues, RuleCondition, RuleField, RuleManager,
        RuleOperator,
    };

    #[derive(Default)]
    struct CapturingRunner {
        jobs: Mutex<Vec<JobSpec>>,
    }

    impl JobRunner for CapturingRunner {
        fn run(
            &self,
            job: &JobSpec,
            _cancel: &CancelToken,
            _on_progress: &mut dyn FnMut(DownloadProgress),
        ) -> JobOutcome {
            std::fs::create_dir_all(&job.folder).unwrap();
            let file = job.folder.join("Awesome VOD Clip.mp4");
            std::fs::write(&file, b"video").unwrap();
            lock(&self.jobs).push(job.clone());
            JobOutcome::Finished {
                files: vec![file],
                format: Some("1080p".to_owned()),
                shared: Vec::new(),
            }
        }
    }

    struct StubCookies;
    impl BrowserCookies for StubCookies {
        fn cookies_for(
            &self,
            _url: &str,
            store_id: Option<&str>,
            _browser: Option<&str>,
        ) -> Option<String> {
            assert_eq!(store_id, Some("firefox-container-3"));
            Some("session=stream_fresh".to_owned())
        }
    }

    let capturer = Arc::new(CapturingRunner::default());
    let test = Test::with_runner(
        PauseRange { min: 0, max: 0 },
        Arc::clone(&capturer) as Arc<dyn JobRunner>,
    );
    let folder = test._folder.path().join("VOD");
    let rules = RuleManager::new(Arc::clone(&test.settings));
    let mut list = rules.list();
    list.push(FolderRule {
        id: "vod-rule".to_owned(),
        name: "VOD".to_owned(),
        enabled: true,
        manual: false,
        join: ConditionJoin::All,
        conditions: vec![RuleCondition {
            field: RuleField::Page,
            operator: RuleOperator::Contains,
            value: "vod.example.org".to_owned(),
            case_sensitive: false,
            join: ConditionJoin::All,
        }],
        folder: folder.display().to_string(),
        folder_overrides: Vec::new(),
        file_name: String::new(),
        missing_values: MissingValues::StandIn,
        preset_id: None,
        download_right_away: None,
        take_browser: None,
        unpack: None,
        seed: None,
        torrent_folder: None,
        cookies_from: None,
        inspect_remote_zip: None,
    });
    rules.save(list).unwrap();

    // 1. HLS stream lands in Pending Ready with page metadata, no probe needed, deduplicates across tokens,
    // and keeps headers/referer/store_id/title when started via DownloadQueue.
    let hls_first = BrowserStream {
        url: "https://cdn.example.com/hls/master.m3u8?token=one".to_owned(),
        kind: StreamKind::Hls,
        name: "master.m3u8".to_owned(),
        mime: "application/vnd.apple.mpegurl".to_owned(),
        size: None,
        resolution: Some("1080p".to_owned()),
        page_url: Some("https://vod.example.org/watch/99".to_owned()),
        page_title: Some("Awesome VOD Clip".to_owned()),
        store_id: Some("firefox-container-3".to_owned()),
        headers: vec![SentHeader {
            name: "Referer".to_owned(),
            value: "https://vod.example.org/watch/99".to_owned(),
        }],
    };
    assert_eq!(
        test.links
            .add_browser_stream(hls_first.clone(), Some("Zen".to_owned()))
            .unwrap(),
        SentLinkOutcome::Pending
    );

    let pending_list = test.links.list();
    assert_eq!(pending_list.len(), 1);
    let hls_entry = &pending_list[0];
    assert_eq!(hls_entry.state, PendingState::Ready);
    assert_eq!(
        hls_entry.preview.as_ref().unwrap().video.title,
        "Awesome VOD Clip"
    );
    assert_eq!(
        test.queue
            .destination(&hls_entry.preview.as_ref().unwrap().video, None, None)
            .folder,
        folder.display().to_string()
    );

    // Same page + stream path with rotated token deduplicates in Pending as AlreadyHere.
    let hls_rotated = BrowserStream {
        url: "https://cdn.example.com/hls/master.m3u8?token=two".to_owned(),
        ..hls_first.clone()
    };
    assert_eq!(
        test.links
            .add_browser_stream(hls_rotated, Some("Zen".to_owned()))
            .unwrap(),
        SentLinkOutcome::AlreadyHere
    );
    assert_eq!(test.links.list().len(), 1);

    let hls_id = hls_entry.id;
    let video_snapshot = hls_entry.preview.as_ref().unwrap().video.clone();
    test.links.start(&[hls_id], "best-video").unwrap();
    wait_until("HLS finishes", || {
        test.queue
            .items()
            .iter()
            .any(|item| item.state == QueueState::Done)
    });
    let jobs = lock(&capturer.jobs);
    assert_eq!(jobs.len(), 1);
    assert_eq!(
        jobs[0].stream_referer.as_deref(),
        Some("https://vod.example.org/watch/99")
    );
    assert_eq!(
        jobs[0].stream_store_id.as_deref(),
        Some("firefox-container-3")
    );
    assert_eq!(jobs[0].stream_title.as_deref(), Some("Awesome VOD Clip"));
    assert_eq!(jobs[0].stream_headers.len(), 1);

    // Sending again after finish flags previous download from History!
    assert!(
        test.history
            .last_download(&video_snapshot.site, &video_snapshot.video_id)
            .unwrap()
            .is_some()
    );

    // 2. Progressive MP4 stream uses direct_runner with headers + container cookies.
    let server = crate::hosts::test_server::TestServer::start(move |request| {
        if request.path.starts_with("/clip.mp4") {
            let cookie = request.header("cookie").unwrap_or_default();
            let referer = request.header("referer").unwrap_or_default();
            if cookie == "session=stream_fresh" && referer == "https://vod.example.org/watch/100" {
                crate::hosts::test_server::Reply::new(200, vec![b'x'; 1024])
                    .with("content-type", "video/mp4")
            } else {
                crate::hosts::test_server::Reply::new(403, "403 Forbidden")
            }
        } else {
            crate::hosts::test_server::Reply::new(404, "not found")
        }
    });

    let direct_test = Test::with_runner(PauseRange { min: 0, max: 0 }, Arc::new(ToolRunner));
    let cookies: Arc<dyn BrowserCookies> = Arc::new(StubCookies);
    direct_test
        .queue
        .set_browser_cookies(Arc::downgrade(&cookies));

    let progressive = BrowserStream {
        url: server.url("/clip.mp4"),
        kind: StreamKind::Progressive,
        name: "clip.mp4".to_owned(),
        mime: "video/mp4".to_owned(),
        size: Some(1024),
        resolution: None,
        page_url: Some("https://vod.example.org/watch/100".to_owned()),
        page_title: Some("Direct Progressive Video".to_owned()),
        store_id: Some("firefox-container-3".to_owned()),
        headers: vec![SentHeader {
            name: "Referer".to_owned(),
            value: "https://vod.example.org/watch/100".to_owned(),
        }],
    };
    assert_eq!(
        direct_test
            .links
            .add_browser_stream(progressive, Some("Zen".to_owned()))
            .unwrap(),
        SentLinkOutcome::Pending
    );
    let prog_id = direct_test.links.list()[0].id;
    direct_test.links.start(&[prog_id], "best-video").unwrap();
    wait_until("progressive browser stream finishes", || {
        direct_test
            .queue
            .items()
            .iter()
            .any(|item| item.state == QueueState::Done)
    });
}

#[test]
fn package_assignment_precedence_detach_dissolve_and_start_in_pending() {
    use crate::packages::PackageStore;
    use crate::rules::{FolderRule, RuleCondition, RuleField, RuleOperator};

    let test = Test::new();
    let packages = PackageStore::new(Arc::clone(&test.database), Arc::clone(&test.settings));
    let rule_folder = test._folder.path().join("RuleVideos");
    test.settings
        .update(|settings| {
            settings.rules.list.push(FolderRule {
                id: "rule-yt".to_owned(),
                name: "YT Rule".to_owned(),
                enabled: true,
                manual: false,
                conditions: vec![RuleCondition {
                    field: RuleField::Site,
                    operator: RuleOperator::Is,
                    value: "YouTube".to_owned(),
                    case_sensitive: false,
                    join: crate::rules::ConditionJoin::All,
                }],
                join: crate::rules::ConditionJoin::All,
                folder: rule_folder.display().to_string(),
                folder_overrides: Vec::new(),
                file_name: String::new(),
                missing_values: crate::rules::MissingValues::LeaveOut,
                preset_id: Some("best-audio".to_owned()),
                download_right_away: None,
                unpack: None,
                seed: None,
                torrent_folder: None,
                take_browser: None,
                cookies_from: None,
                inspect_remote_zip: None,
            });
        })
        .unwrap();

    let pkg = packages
        .create_or_resurrect(
            "Batch Pack",
            &test._folder.path().join("Packages").display().to_string(),
            true,
            None,
        )
        .unwrap();

    let first_url = "https://youtube.com/watch?v=pack1";
    let second_url = "https://youtube.com/watch?v=pack2";
    let list_url = "https://youtube.com/@somechannel";
    test.links
        .add(&[first_url.to_owned(), second_url.to_owned()])
        .unwrap();
    let list_id = test.links.add_to_pick(list_url).unwrap();
    wait_until("videos are read", || {
        test.links
            .list()
            .iter()
            .filter(|link| link.state == PendingState::Ready)
            .count()
            == 2
    });

    let all = test.links.list();
    let first_id = all.iter().find(|link| link.link == first_url).unwrap().id;
    let second_id = all.iter().find(|link| link.link == second_url).unwrap().id;

    // Bulk assignment skips NeedsPicking and sets package_id on eligible entries.
    let updated = test
        .links
        .set_packages(&[first_id, second_id, list_id], Some(pkg.id))
        .unwrap();
    assert_eq!(updated, 2);
    assert_eq!(
        test.links
            .list()
            .iter()
            .find(|link| link.id == list_id)
            .unwrap()
            .package_id,
        None
    );

    // One-off set_folder detaches from the package.
    let custom_folder = test._folder.path().join("OneOff");
    test.links
        .set_folder(second_id, Some(custom_folder.display().to_string()))
        .unwrap();
    let second_link = test
        .links
        .list()
        .into_iter()
        .find(|link| link.id == second_id)
        .unwrap();
    assert_eq!(second_link.package_id, None);
    assert_eq!(
        second_link.folder.as_deref(),
        Some(custom_folder.display().to_string().as_str())
    );

    // Starting the packaged link forwards package_id to DownloadQueue and keeps rule preset (best-audio).
    test.links.start(&[first_id], "best-video").unwrap();
    wait_until("started item reaches queue", || {
        !test.queue.items().is_empty()
    });
    let queued = test.queue.items().into_iter().next().unwrap();
    assert_eq!(queued.package_id, Some(pkg.id));
    assert_eq!(queued.folder, pkg.folder);
    assert_eq!(
        queued.preset.as_ref().map(|p| p.id.as_str()),
        Some("best-audio")
    );
    assert_eq!(
        queued.folder_from,
        Some(crate::downloads::FolderFrom::Package {
            id: pkg.id,
            name: pkg.name.clone(),
        })
    );

    // Dissolve clears remaining pending links in the package without deleting them.
    test.links.set_packages(&[second_id], Some(pkg.id)).unwrap();
    assert_eq!(test.links.dissolve_package(pkg.id).unwrap(), 1);
    assert_eq!(
        test.links
            .list()
            .into_iter()
            .find(|link| link.id == second_id)
            .unwrap()
            .package_id,
        None
    );

    // Adding links with an explicit package_id assigns every newly inserted link to that package.
    let batch = [
        "https://example.com/ep-001.mp4".to_owned(),
        "https://example.com/ep-002.mp4".to_owned(),
    ];
    let added = test.links.add_with_package(&batch, Some(pkg.id)).unwrap();
    assert_eq!(added.added, 2);
    for url in &batch {
        let entry = test
            .links
            .list()
            .into_iter()
            .find(|link| &link.link == url)
            .expect("inserted batch link");
        assert_eq!(entry.package_id, Some(pkg.id));
    }
}

#[test]
fn remembers_removed_links_under_removed_before_and_supports_undo_manual_add_start_and_clear() {
    let test = Test::new();
    let url = "https://youtube.com/watch?v=rem01";
    let url_variant = "https://youtu.be/rem01";
    let mut rem01_video = video_at(url);
    rem01_video.video_id = "rem01".to_owned();
    test.reader.answer(url, Ok(fetched(rem01_video.clone())));
    test.reader.answer(url_variant, Ok(fetched(rem01_video)));

    let mut rem02_video = video_at("https://youtube.com/watch?v=rem02");
    rem02_video.video_id = "rem02".to_owned();
    test.reader.answer(
        "https://youtube.com/watch?v=rem02",
        Ok(fetched(rem02_video)),
    );

    // 1. Add and remove a link, then verify Undo clears its removed_links record cleanly.
    test.links.add(&[url.to_owned()]).unwrap();
    wait_until("first link read", || {
        test.links
            .list()
            .iter()
            .any(|link| link.link == url && link.state == PendingState::Ready)
    });
    let first_id = test.links.list()[0].id;
    test.links.remove(&[first_id]).unwrap();
    assert!(test.links.removed_links_count().unwrap() >= 1);
    assert_eq!(test.links.restore_removed().unwrap(), 1);
    assert_eq!(test.links.removed_links_count().unwrap(), 0);
    assert!(!test.links.list()[0].removed_before);

    // 2. Remove it permanently (no Undo), enable Download Right Away, and re-add via batch / variant URL.
    test.links.remove(&[first_id]).unwrap();
    assert!(test.links.removed_links_count().unwrap() >= 1);
    test.settings
        .update(|settings| settings.adding.download_right_away = true)
        .unwrap();

    test.links
        .add(&[
            url_variant.to_owned(),
            "https://youtube.com/watch?v=rem02".to_owned(),
        ])
        .unwrap();
    wait_until("re-added variant read without auto-starting", || {
        test.links
            .list()
            .iter()
            .any(|link| link.link == url_variant && link.state == PendingState::Ready)
    });
    let variant_entry = test
        .links
        .list()
        .into_iter()
        .find(|link| link.link == url_variant)
        .unwrap();
    assert!(variant_entry.removed_before);
    assert!(
        test.queue
            .items()
            .iter()
            .all(|item| item.video.video_id != "rem01")
    );

    // Start All skips Removed Before links.
    test.links.remove(&[variant_entry.id]).unwrap();
    test.settings
        .update(|settings| settings.adding.download_right_away = false)
        .unwrap();
    test.links
        .add(&[
            url_variant.to_owned(),
            "https://youtube.com/watch?v=rem02".to_owned(),
        ])
        .unwrap();
    wait_until("both ready", || {
        test.links
            .list()
            .iter()
            .filter(|link| link.state == PendingState::Ready)
            .count()
            == 2
    });
    assert_eq!(test.links.start_all("best-video").unwrap(), 1);
    wait_until("only rem02 started", || {
        test.links.list().len() == 1 && !test.queue.items().is_empty()
    });
    let remaining = test.links.list().into_iter().next().unwrap();
    assert_eq!(remaining.link, url_variant);
    assert!(remaining.removed_before);

    // 3. Single-link manual add promotes the existing Removed Before link back to Ready.
    test.links.add(&[url_variant.to_owned()]).unwrap();
    let promoted = test.links.list().into_iter().next().unwrap();
    assert!(!promoted.removed_before);

    // 4. Remove again, re-add via batch, and explicitly start it -> clears removed_links marker.
    test.links.remove(&[promoted.id]).unwrap();
    test.links
        .add_from_files(&[url_variant.to_owned()])
        .unwrap();
    wait_until("batch re-add ready as Removed Before", || {
        test.links
            .list()
            .first()
            .is_some_and(|link| link.state == PendingState::Ready && link.removed_before)
    });
    let restarted_id = test.links.list()[0].id;
    test.links.start(&[restarted_id], "best-video").unwrap();
    assert_eq!(test.links.removed_links_count().unwrap(), 0);

    // 5. Clear Removed Links clears stored markers and updates live Pending entries.
    test.links.add(&[url.to_owned()]).unwrap();
    wait_until("re-added for clear test", || {
        test.links
            .list()
            .first()
            .is_some_and(|link| link.state == PendingState::Ready)
    });
    let clear_id = test.links.list()[0].id;
    test.links.remove(&[clear_id]).unwrap();
    test.links.add_from_files(&[url.to_owned()]).unwrap();
    assert!(test.links.list()[0].removed_before);
    assert!(test.links.clear_removed_links().unwrap() >= 1);
    assert_eq!(test.links.removed_links_count().unwrap(), 0);
    assert!(!test.links.list()[0].removed_before);
}

#[test]
fn ask_every_time_stays_in_pending_on_right_away_and_starts_with_quality() {
    let test = Test::new();
    test.links
        .presets
        .set_default(crate::presets::ASK_PRESET_ID)
        .unwrap();
    let mut adding = test.links.options();
    adding.download_right_away = true;
    test.links.set_options(adding).unwrap();

    let url = "https://www.youtube.com/watch?v=askvid01";
    assert_eq!(test.links.add_sent(&[url.to_owned()]).unwrap().added, 1);

    wait_until(
        "copied video stays Ready in Pending instead of auto-starting",
        || {
            test.link(url)
                .is_some_and(|pending| pending.state == PendingState::Ready)
        },
    );
    assert!(test.queue.items().is_empty());

    let pending_id = test.link(url).unwrap().id;
    test.links
        .start_with_quality(
            pending_id,
            crate::presets::ASK_PRESET_ID,
            crate::formats::QualitySelection {
                mode: crate::formats::QualityMode::Audio,
                format_selector: "251".to_owned(),
                container: None,
                audio_format: Some(crate::presets::AudioFormat::Mp3),
                height: None,
                summary: "Opus 160 kbps -> MP3".to_owned(),
                embed_subtitles: false,
                subtitle_languages: "en.*".to_owned(),
                clip_range: None,
                exact_cut: false,
            },
        )
        .unwrap();

    assert!(test.links.list().is_empty());
    let queued = test.queue.items();
    assert_eq!(queued.len(), 1);
    let args = queued[0].preset.as_ref().unwrap().to_args().unwrap();
    assert_eq!(&args[..3], ["-f", "251", "-x"]);
    assert!(args.contains(&"mp3".to_owned()));
}

#[test]
fn pending_folds_cross_host_mirrors_respects_size_mismatch_and_persists_switches() {
    let test = Test::new();
    let mf_url = "https://www.mediafire.com/file/mf1/CoolMod_v3.zip/file";
    let mega_url = "https://mega.nz/file/mega1#SecretKey";
    let diff_size_url = "https://pixeldrain.com/u/pd1";

    let mf_video = VideoInfo {
        site: "mediafire".to_owned(),
        site_name: "mediafire.com".to_owned(),
        video_id: "mf1".to_owned(),
        url: mf_url.to_owned(),
        title: "CoolMod_v3.zip".to_owned(),
        files: Some(FileContents {
            count: 1,
            bytes: 12_345,
        }),
        post: None,
        duration_seconds: None,
        best_height: None,
        ..video_at(mf_url)
    };
    let mega_video = VideoInfo {
        site: "mega".to_owned(),
        site_name: "mega.nz".to_owned(),
        video_id: "mega1".to_owned(),
        url: mega_url.to_owned(),
        title: "coolmod_v3.zip".to_owned(),
        files: Some(FileContents {
            count: 1,
            bytes: 12_345,
        }),
        post: None,
        duration_seconds: None,
        best_height: None,
        ..video_at(mega_url)
    };
    let diff_size_video = VideoInfo {
        site: "pixeldrain".to_owned(),
        site_name: "pixeldrain.com".to_owned(),
        video_id: "pd1".to_owned(),
        url: diff_size_url.to_owned(),
        title: "CoolMod_v3.zip".to_owned(),
        files: Some(FileContents {
            count: 1,
            bytes: 99_999,
        }),
        post: None,
        duration_seconds: None,
        best_height: None,
        ..video_at(diff_size_url)
    };

    test.reader.answer(mf_url, Ok(fetched(mf_video.clone())));
    test.reader.answer(mega_url, Ok(fetched(mega_video)));
    test.reader
        .answer(diff_size_url, Ok(fetched(diff_size_video)));

    test.add(&[mf_url]);
    test.wait_until_read(mf_url);
    test.add(&[mega_url]);
    wait_until("mega mirror folds into mediafire entry", || {
        test.links.list().len() == 1 && test.links.list()[0].mirrors.len() >= 2
    });
    assert_eq!(test.links.list().len(), 1);
    let folded_entry = test.links.list().into_iter().next().unwrap();
    assert!(
        folded_entry.mirrors.iter().any(|m| m.url == mf_url)
            && folded_entry.mirrors.iter().any(|m| m.url == mega_url)
    );

    // Different known non-zero byte size must NOT fold.
    test.add(&[diff_size_url]);
    test.wait_until_read(diff_size_url);
    assert_eq!(test.links.list().len(), 2);

    // Reopen preserves mirrors JSON.
    let reopened = test.reopen();
    let persisted = reopened
        .list()
        .into_iter()
        .find(|entry| entry.id == folded_entry.id)
        .unwrap();
    assert!(persisted.mirrors.len() >= 2);

    // Switching mirror re-points the entry and re-reads.
    let target_url = persisted
        .mirrors
        .iter()
        .find(|m| m.url != persisted.link)
        .unwrap()
        .url
        .clone();
    reopened.switch_mirror(persisted.id, &target_url).unwrap();
    wait_until("switched mirror finishes reading", || {
        reopened
            .list()
            .into_iter()
            .find(|entry| entry.id == persisted.id)
            .is_some_and(|entry| entry.link == target_url && entry.state == PendingState::Ready)
    });

    // Pending-to-Queue fold: enqueue mediafire item, then add a cross-host mirror to Pending.
    let queue_url = "https://www.mediafire.com/file/q1/QueuedPack_v1.zip/file";
    let queue_alt = "https://mega.nz/file/q1alt#key";
    let queued_video = VideoInfo {
        site: "mediafire".to_owned(),
        site_name: "mediafire.com".to_owned(),
        video_id: "q1".to_owned(),
        url: queue_url.to_owned(),
        title: "QueuedPack_v1.zip".to_owned(),
        files: Some(FileContents {
            count: 1,
            bytes: 55_555,
        }),
        post: None,
        duration_seconds: None,
        best_height: None,
        ..video_at(queue_url)
    };
    let queued_alt_video = VideoInfo {
        site: "mega".to_owned(),
        site_name: "mega.nz".to_owned(),
        video_id: "q1alt".to_owned(),
        url: queue_alt.to_owned(),
        title: "QueuedPack_v1.zip".to_owned(),
        files: Some(FileContents {
            count: 1,
            bytes: 55_555,
        }),
        post: None,
        duration_seconds: None,
        best_height: None,
        ..video_at(queue_alt)
    };
    test.queue.add_post(queued_video).unwrap();
    test.reader.answer(queue_alt, Ok(fetched(queued_alt_video)));
    test.add(&[queue_alt]);
    wait_until("pending mirror folds into active queue item", || {
        test.links.list().iter().all(|l| l.link != queue_alt)
            && test.queue.items().iter().any(|item| {
                item.video.video_id == "q1" && item.mirrors.iter().any(|m| m.url == queue_alt)
            })
    });
}

#[test]
fn pending_batch_slug_folds_failed_sibling_and_try_next_mirror_recovers() {
    let test = Test::new();
    let working = "https://www.mediafire.com/file/ok9/ShaderPack_v9.zip/file";
    let failing = "https://buzzheavier.com/fail9/ShaderPack_v9.zip";
    test.reader.answer(
        failing,
        Err(PreviewError::Unavailable {
            detail: "expired".to_owned(),
        }),
    );
    test.reader.answer(
        working,
        Ok(fetched(VideoInfo {
            site: "mediafire".to_owned(),
            site_name: "mediafire.com".to_owned(),
            video_id: "ok9".to_owned(),
            url: working.to_owned(),
            title: "ShaderPack_v9.zip".to_owned(),
            files: Some(FileContents {
                count: 1,
                bytes: 2048,
            }),
            post: None,
            duration_seconds: None,
            best_height: None,
            ..video_at(working)
        })),
    );
    test.add(&[failing, working]);
    wait_until("batch sibling folds into working entry", || {
        test.links.list().len() == 1
            && test.links.list()[0].state == PendingState::Ready
            && test.links.list()[0].mirrors.len() >= 2
    });
    let entry = test.links.list().into_iter().next().unwrap();
    assert_eq!(entry.link, working);
    let failed_mirror = entry
        .mirrors
        .iter()
        .find(|m| m.url == failing)
        .expect("failed sibling recorded as mirror");
    assert_eq!(failed_mirror.status, crate::mirrors::MirrorStatus::Dead);

    // Manually test try_next_mirror when a failed Pending item has an untried alternate.
    let alt_ok = "https://mega.nz/file/recov1#key";
    let primary_fail = "https://www.mediafire.com/file/failonly/Pack.zip/file";
    test.reader.answer(
        primary_fail,
        Err(PreviewError::Unavailable {
            detail: "gone".to_owned(),
        }),
    );
    test.reader.answer(
        alt_ok,
        Ok(fetched(VideoInfo {
            site: "mega".to_owned(),
            site_name: "mega.nz".to_owned(),
            video_id: "recov1".to_owned(),
            url: alt_ok.to_owned(),
            title: "Pack.zip".to_owned(),
            files: Some(FileContents {
                count: 1,
                bytes: 1024,
            }),
            post: None,
            duration_seconds: None,
            best_height: None,
            ..video_at(alt_ok)
        })),
    );
    test.links.add(&[primary_fail.to_owned()]).unwrap();
    test.wait_until_read(primary_fail);
    let failing_id = test.link(primary_fail).unwrap().id;
    {
        let mut state = lock(&test.links.state);
        let entry = state
            .entries
            .iter_mut()
            .find(|e| e.id == failing_id)
            .unwrap();
        entry.mirrors.push(crate::mirrors::MirrorEntry {
            url: alt_ok.to_owned(),
            host_name: "mega.nz".to_owned(),
            status: crate::mirrors::MirrorStatus::Untried,
            kind: crate::mirrors::MirrorKind::Mirror,
            error_kind: None,
            site: Some("mega".to_owned()),
            video_id: Some("recov1".to_owned()),
            checksum: None,
        });
        test.links.store.update(entry).unwrap();
    }
    test.links.try_next_mirror(failing_id).unwrap();
    wait_until("try_next_mirror recovers on untried alternate", || {
        test.links
            .list()
            .into_iter()
            .find(|e| e.id == failing_id)
            .is_some_and(|e| e.link == alt_ok && e.state == PendingState::Ready)
    });
}

#[test]
fn inspect_remote_zip_populates_shared_files_and_respects_history_left_out() {
    use std::io::{Cursor, Write};
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use crate::hosts::test_server::{Reply, TestServer};

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        zip.start_file("a.txt", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"alpha").unwrap();
        zip.start_file("sub/b.txt", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"beta!").unwrap();
        zip.finish().unwrap();
    }
    let archive = cursor.into_inner();
    let total = archive.len() as u64;
    let server = TestServer::start(move |request| {
        if let Some(range) = request.header("range") {
            let span = range.strip_prefix("bytes=").unwrap();
            let (s, e) = span.split_once('-').unwrap();
            let start = s.parse::<usize>().unwrap();
            let end = e
                .parse::<usize>()
                .unwrap_or(archive.len() - 1)
                .min(archive.len() - 1);
            let slice = archive[start..=end].to_vec();
            return Reply::new(206, slice)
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

    let url = server.url("/bundle.zip");
    let mut video = shared_folder_at(&url);
    video.site = "127.0.0.1".to_owned();
    video.site_name = "127.0.0.1".to_owned();
    video.video_id = "zip-pending".to_owned();
    video.title = "bundle.zip".to_owned();
    video.shared_files.clear();
    video.files = Some(crate::metadata::FileContents {
        count: 1,
        bytes: total,
    });
    video.direct = Some(crate::metadata::DirectDetails {
        archive_size: Some(total),
        remote_zip_inspectable: true,
        ..crate::metadata::DirectDetails::default()
    });

    let test = Test::new();
    // Pretend `a.txt` was previously downloaded from this archive.
    test.history
        .record(
            &video,
            &crate::history::NewDownload {
                preset: "Files".to_owned(),
                file_path: "C:\\dl\\a.txt".to_owned(),
                files: vec![crate::history::SavedFile {
                    path: "C:\\dl\\a.txt".to_owned(),
                    size: Some(5),
                }],
                file_size: Some(5),
                format: None,
                downloaded_at: 1,
                origin: crate::history::HistoryOrigin::Tsundoku,
                kind: rules::DownloadKind::File,
                share_paths: vec!["a.txt".to_owned()],
                rule_details: crate::history::RuleDetails::default(),
            },
        )
        .unwrap();

    test.reader.answer(&url, Ok(fetched(video)));
    test.links.add(std::slice::from_ref(&url)).unwrap();
    wait_until("pending zip read", || {
        test.link(&url)
            .is_some_and(|entry| entry.state == PendingState::Ready)
    });
    let id = test.link(&url).unwrap().id;

    let outcome = test.links.inspect_remote_zip(id).unwrap();
    let crate::remote_zip::RemoteZipInspectOutcome::Inspected { video: inspected } = outcome else {
        panic!("expected Inspected");
    };
    assert_eq!(inspected.shared_files.len(), 2);
    assert!(
        !inspected.shared_files[0].picked,
        "a.txt already downloaded"
    );
    assert!(inspected.shared_files[1].picked, "sub/b.txt left out");
}

#[test]
fn add_browser_images_deduplicates_keeps_headers_in_memory_and_reuses_package() {
    let test = Test::new();
    let batch = crate::browser::BrowserImageBatch {
        images: vec![
            crate::browser::BrowserImage {
                url: "https://cdn.example.com/gallery/01.jpg".to_owned(),
                name: "01.jpg".to_owned(),
                format: "jpg".to_owned(),
                width: Some(1920),
                height: Some(1080),
            },
            crate::browser::BrowserImage {
                url: "https://cdn.example.com/gallery/02.png".to_owned(),
                name: "02.png".to_owned(),
                format: "png".to_owned(),
                width: Some(800),
                height: Some(600),
            },
            crate::browser::BrowserImage {
                url: "https://cdn.example.com/gallery/01.jpg".to_owned(),
                name: "01-dup.jpg".to_owned(),
                format: "jpg".to_owned(),
                width: Some(1920),
                height: Some(1080),
            },
            crate::browser::BrowserImage {
                url: "data:image/png;base64,iVBORw0KGgo=".to_owned(),
                name: "icon.png".to_owned(),
                format: "png".to_owned(),
                width: Some(16),
                height: Some(16),
            },
        ],
        page_url: Some("https://gallery.example.org/post/1".to_owned()),
        page_title: Some("Gallery Post".to_owned()),
        store_id: Some("firefox-default".to_owned()),
        package_name: Some("Gallery Post".to_owned()),
        headers: vec![crate::browser::SentHeader {
            name: "Referer".to_owned(),
            value: "https://gallery.example.org/post/1".to_owned(),
        }],
    };

    let first = test
        .links
        .add_browser_images(batch.clone(), Some("Zen".to_owned()))
        .unwrap();
    assert_eq!(first.added, 2);
    assert_eq!(first.already_here, 0);
    let pkg_id = first.package_id.expect("package created");

    let list = test.links.list();
    assert_eq!(list.len(), 2);
    assert!(list.iter().all(|entry| entry.state == PendingState::Ready));
    assert!(list.iter().all(|entry| entry.package_id == Some(pkg_id)));

    {
        let state = crate::sync::lock(&test.links.state);
        for entry in &list {
            let headers = state.direct_headers.get(&entry.id).unwrap();
            assert_eq!(headers[0].name, "Referer");
        }
    }

    // Resending the same URLs with a case-variant package name deduplicates and reuses the active package.
    let mut second_batch = batch;
    second_batch.package_name = Some("gallery post".to_owned());
    let second = test
        .links
        .add_browser_images(second_batch, Some("Zen".to_owned()))
        .unwrap();
    assert_eq!(second.added, 0);
    assert_eq!(second.already_here, 2);
    assert_eq!(second.package_id, Some(pkg_id));
}

#[test]
fn what_is_picked_from_a_page_goes_in_one_package_and_its_link_leaves() {
    use crate::page_files::{Looked, PageFiles, PageItem};

    let test = Test::new();
    let page = "https://www.example.com/sketchbook";
    test.reader.answer(page, Err(PreviewError::UnsupportedSite));
    test.links.add(&[page.to_owned()]).unwrap();
    test.wait_until_read(page);
    let unsupported = test.links.list()[0].id;

    let item = |url: &str, name: &str, group: &str| PageItem {
        url: url.to_owned(),
        name: name.to_owned(),
        group: group.to_owned(),
        site: "example.com".to_owned(),
        width: None,
        height: None,
    };
    let items = vec![
        item("https://www.example.com/pack.zip", "pack.zip", "archives"),
        item("https://www.example.com/cover.jpg", "cover.jpg", "images"),
    ];
    let looked = Looked {
        files: PageFiles {
            url: page.to_owned(),
            title: "Sketchbook".to_owned(),
            site: "example.com".to_owned(),
            from_browser: false,
            items: items.clone(),
        },
        browser: None,
        store_id: None,
    };
    let picked: Vec<&PageItem> = items.iter().collect();
    let links = ["https://youtu.be/jNQXAC9IVRw".to_owned()];
    let outcome = test
        .links
        .add_page_files(&looked, &picked, &links, "Sketchbook")
        .unwrap();
    test.links.page_looked_at(unsupported).unwrap();
    assert_eq!((outcome.added, outcome.already_here), (3, 0));
    assert!(outcome.package_id.is_some());

    let list = test.links.list();
    assert_eq!(list.len(), 3, "the page's own link left");
    assert!(
        list.iter()
            .all(|link| link.package_id == outcome.package_id)
    );
    let pack = &list[0];
    assert_eq!(pack.state, PendingState::Ready);
    let video = &pack.preview.as_ref().unwrap().video;
    assert_eq!(video.title, "pack.zip");
    assert_eq!(video.thumbnail_url, None);
    let direct = video.direct.as_ref().unwrap();
    assert_eq!(direct.page.as_deref(), Some(page));
    assert!(!direct.from_browser && direct.size_unknown);

    // Again: nothing twice, and the same package.
    let again = test
        .links
        .add_page_files(&looked, &picked, &links, "sketchbook")
        .unwrap();
    assert_eq!((again.added, again.already_here), (0, 3));
    assert_eq!(again.package_id, outcome.package_id);
}

#[test]
fn filters_pixiv_banned_tags_for_non_manual_origins_only() {
    use crate::metadata::VideoTag;

    let pixiv_banned = "https://www.pixiv.net/artworks/70001";
    let pixiv_ok = "https://www.pixiv.net/artworks/70002";
    let youtube_same_tag = "https://www.youtube.com/watch?v=yt70003";
    let pixiv_file = "https://www.pixiv.net/artworks/70004";
    let pixiv_page = "https://www.pixiv.net/artworks/70005";
    let pixiv_manual = "https://www.pixiv.net/artworks/70006";
    let pixiv_sent = "https://www.pixiv.net/artworks/70007";

    let test = Test::new();
    let pixiv_info = |id: &str, url: &str, tags: Vec<VideoTag>| VideoInfo {
        site: "pixiv".to_owned(),
        site_name: "pixiv.net".to_owned(),
        video_id: id.to_owned(),
        url: url.to_owned(),
        title: format!("Art {id}"),
        tags,
        ..video_at(url)
    };
    test.reader.answer(
        pixiv_banned,
        Ok(fetched(pixiv_info(
            "70001",
            pixiv_banned,
            vec![VideoTag::named("R-18G")],
        ))),
    );
    test.reader.answer(
        pixiv_ok,
        Ok(fetched(pixiv_info(
            "70002",
            pixiv_ok,
            vec![VideoTag::named("R-18")],
        ))),
    );
    test.reader.answer(
        youtube_same_tag,
        Ok(fetched(VideoInfo {
            tags: vec![VideoTag::named("R-18G")],
            ..video_at(youtube_same_tag)
        })),
    );
    test.reader.answer(
        pixiv_file,
        Ok(fetched(pixiv_info(
            "70004",
            pixiv_file,
            vec![VideoTag::named("AI生成")],
        ))),
    );
    test.reader.answer(
        pixiv_page,
        Ok(fetched(pixiv_info(
            "70005",
            pixiv_page,
            vec![VideoTag::named("R-18G")],
        ))),
    );
    test.reader.answer(
        pixiv_manual,
        Ok(fetched(pixiv_info(
            "70006",
            pixiv_manual,
            vec![VideoTag::named("R-18G")],
        ))),
    );
    test.reader.answer(
        pixiv_sent,
        Ok(fetched(pixiv_info(
            "70007",
            pixiv_sent,
            vec![VideoTag::named("R-18G")],
        ))),
    );

    test.settings
        .update(|settings| {
            settings.downloads.pixiv_banned_tags = vec!["R-18G".to_owned(), "AI*".to_owned()];
        })
        .unwrap();

    test.copy(&[pixiv_banned, pixiv_ok, youtube_same_tag]);
    test.links.add_from_files(&[pixiv_file.to_owned()]).unwrap();
    test.links.add_from_page(&[pixiv_page.to_owned()]).unwrap();
    test.links.add(&[pixiv_manual.to_owned()]).unwrap();
    test.links.add_sent(&[pixiv_sent.to_owned()]).unwrap();

    wait_until("all links finish reading", || {
        test.reader.reads().len() == 7
            && test
                .links
                .list()
                .iter()
                .all(|link| !matches!(link.state, PendingState::Waiting | PendingState::Reading))
    });

    assert!(test.link(pixiv_banned).is_none());
    assert!(test.link(pixiv_file).is_none());
    assert!(test.link(pixiv_page).is_none());
    assert_eq!(test.link(pixiv_ok).unwrap().state, PendingState::Ready);
    assert_eq!(
        test.link(youtube_same_tag).unwrap().state,
        PendingState::Ready
    );
    assert_eq!(test.link(pixiv_manual).unwrap().state, PendingState::Ready);
    assert_eq!(test.link(pixiv_sent).unwrap().state, PendingState::Ready);
}

fn test_more(url: &str, cursor: &str) -> crate::listing::ListingMore {
    crate::listing::ListingMore {
        link: url.to_owned(),
        title: "Creator".to_owned(),
        read: 1,
        cursor: Some(cursor.to_owned()),
        channel_id: None,
        media: None,
        cookie_source: None,
        cookie_container: None,
    }
}

fn test_saved_listing(url: &str, initial_id: &str) -> Listing {
    Listing {
        kind: ListingKind::Account,
        url: url.to_owned(),
        title: "Creator".to_owned(),
        uploader: Some("Creator".to_owned()),
        site_name: "pixiv.net".to_owned(),
        thumbnail_url: None,
        items: vec![ListedItem {
            video: video_at(&format!("{url}/artworks/{initial_id}")),
            approximate_date: None,
            last_download: None,
            in_queue: false,
        }],
        more: Some(test_more(url, "page-2")),
        newest_only: true,
        total: None,
        media_total: None,
        pace: None,
        also_read: Vec::new(),
        resolved_cookies: None,
    }
}

#[test]
fn background_load_more_persists_batches_and_streams_events() {
    let test = Test::new();
    let url = "https://www.pixiv.net/users/101";
    let id = test.links.add_to_pick(url).unwrap();
    test.links
        .listings
        .save(id, &test_saved_listing(url, "1"), 100)
        .unwrap();

    let next_more = test_more(url, "page-3");
    let batch = crate::listing::MoreItems {
        items: vec![
            ListedItem {
                video: video_at(&format!("{url}/artworks/2")),
                approximate_date: None,
                last_download: None,
                in_queue: false,
            },
            ListedItem {
                video: video_at(&format!("{url}/artworks/3")),
                approximate_date: None,
                last_download: None,
                in_queue: false,
            },
        ],
        more: Some(next_more),
        total: Some(10),
    };
    test.reader.answer_more(url, vec![batch], None);

    test.links
        .load_more(id, test_more(url, "page-2"), crate::listing::MoreRead::Next)
        .unwrap();

    wait_until("background load more finishes", || {
        lock(&test.listener.load_more_events)
            .iter()
            .any(|event| matches!(event, PendingLoadMoreEvent::Finished { id: event_id, .. } if *event_id == id))
    });

    let (saved, _) = test.links.listings.load(id).unwrap().unwrap();
    assert_eq!(saved.items.len(), 3);
    assert_eq!(saved.total, Some(10));
    assert_eq!(
        saved.more.as_ref().and_then(|more| more.cursor.as_deref()),
        Some("page-3")
    );
    let link = test.link(url).unwrap();
    assert_eq!(link.load_more_state, None);
    assert_eq!(link.load_more_error, None);
    assert_eq!(link.saved_listing.as_ref().unwrap().item_count, 3);
    let events = lock(&test.listener.load_more_events);
    assert!(events.iter().any(|event| matches!(event, PendingLoadMoreEvent::Items { id: event_id, batch } if *event_id == id && batch.items.len() == 2)));
    assert!(events.iter().any(|event| matches!(event, PendingLoadMoreEvent::Finished { id: event_id, error: None, item_count: 3 } if *event_id == id)));
}

#[test]
fn background_load_more_serializes_same_site_and_runs_different_sites_in_parallel() {
    let test = Test::new();
    test.settings
        .update(|settings| {
            settings.downloads.at_once = 3;
        })
        .unwrap();

    let yt_a = "https://www.youtube.com/@alpha/videos";
    let yt_b = "https://www.youtube.com/@beta/videos";
    let px_a = "https://www.pixiv.net/users/202";
    let id_yt_a = test.links.add_to_pick(yt_a).unwrap();
    let id_yt_b = test.links.add_to_pick(yt_b).unwrap();
    let id_px_a = test.links.add_to_pick(px_a).unwrap();

    test.reader.hold_more(yt_a);
    test.reader.hold_more(px_a);

    test.links
        .load_more(
            id_yt_a,
            test_more(yt_a, "p2"),
            crate::listing::MoreRead::All,
        )
        .unwrap();
    test.links
        .load_more(
            id_yt_b,
            test_more(yt_b, "p2"),
            crate::listing::MoreRead::All,
        )
        .unwrap();
    test.links
        .load_more(
            id_px_a,
            test_more(px_a, "p2"),
            crate::listing::MoreRead::All,
        )
        .unwrap();

    wait_until("yt_a and px_a run concurrently while yt_b queues", || {
        test.reader.active_more_count() == 2
    });
    assert_eq!(test.reader.max_concurrent_more(), 2);
    assert_eq!(
        test.links.load_more_status(id_yt_a).unwrap().state,
        LoadMoreState::Loading
    );
    assert_eq!(
        test.links.load_more_status(id_px_a).unwrap().state,
        LoadMoreState::Loading
    );
    assert_eq!(
        test.links.load_more_status(id_yt_b).unwrap().state,
        LoadMoreState::Queued
    );
    assert!(!test.reader.more_reads().contains(&yt_b.to_owned()));

    test.reader.release_more(yt_a);
    test.reader.release_more(px_a);

    wait_until("yt_b starts and finishes after yt_a releases", || {
        test.links.load_more_status(id_yt_a).is_none()
            && test.links.load_more_status(id_yt_b).is_none()
            && test.links.load_more_status(id_px_a).is_none()
            && test.reader.more_reads().contains(&yt_b.to_owned())
    });
}

#[test]
fn background_load_more_cancels_cleanly_on_stop_remove_picked_and_cookie_change() {
    let test = Test::new();
    let stop_url = "https://www.youtube.com/@stop/videos";
    let remove_url = "https://www.pixiv.net/users/301";
    let pick_url = "https://www.instagram.com/pick_user/";
    let cookie_url = "https://www.tumblr.com/cookie_blog";

    let stop_id = test.links.add_to_pick(stop_url).unwrap();
    let remove_id = test.links.add_to_pick(remove_url).unwrap();
    let pick_id = test.links.add_to_pick(pick_url).unwrap();
    let cookie_id = test.links.add_to_pick(cookie_url).unwrap();

    for url in [stop_url, remove_url, pick_url, cookie_url] {
        test.reader.hold_more(url);
    }
    test.settings
        .update(|settings| {
            settings.downloads.at_once = 4;
        })
        .unwrap();

    test.links
        .load_more(
            stop_id,
            test_more(stop_url, "p2"),
            crate::listing::MoreRead::All,
        )
        .unwrap();
    test.links
        .load_more(
            remove_id,
            test_more(remove_url, "p2"),
            crate::listing::MoreRead::All,
        )
        .unwrap();
    test.links
        .load_more(
            pick_id,
            test_more(pick_url, "p2"),
            crate::listing::MoreRead::All,
        )
        .unwrap();
    test.links
        .load_more(
            cookie_id,
            test_more(cookie_url, "p2"),
            crate::listing::MoreRead::All,
        )
        .unwrap();

    wait_until("all four load more jobs are active", || {
        test.reader.active_more_count() == 4
    });

    test.links.cancel_load_more(&[stop_id]);
    test.links.remove(&[remove_id]).unwrap();
    test.links.picked(pick_id).unwrap();
    test.links
        .set_cookie_source(
            cookie_id,
            Some(crate::browsers::CookieSource {
                browser: Some(crate::settings::CookiesBrowser::Zen),
                profile: Some("default".to_owned()),
                container: Some("Personal".to_owned()),
            }),
        )
        .unwrap();

    wait_until("all cancelled jobs stop", || {
        test.reader.active_more_count() == 0
            && test.links.load_more_status(stop_id).is_none()
            && test.links.load_more_status(remove_id).is_none()
            && test.links.load_more_status(pick_id).is_none()
            && test.links.load_more_status(cookie_id).is_none()
    });
}

#[test]
fn background_load_more_records_errors_and_clears_on_retry() {
    let test = Test::new();
    let url = "https://www.pixiv.net/users/401";
    let id = test.links.add_to_pick(url).unwrap();
    test.reader.answer_more(
        url,
        Vec::new(),
        Some(PreviewError::Failed {
            detail: "network broke".to_owned(),
        }),
    );

    test.links
        .load_more(id, test_more(url, "p2"), crate::listing::MoreRead::Next)
        .unwrap();

    wait_until("error is recorded on pending link", || {
        test.link(url)
            .is_some_and(|link| link.load_more_state.is_none() && link.load_more_error.is_some())
    });

    assert_eq!(
        test.link(url).unwrap().load_more_error,
        Some(PreviewError::Failed {
            detail: "network broke".to_owned(),
        })
    );

    test.reader.answer_more(url, Vec::new(), None);
    test.links
        .load_more(id, test_more(url, "p2"), crate::listing::MoreRead::Next)
        .unwrap();

    wait_until("retry clears error", || {
        test.link(url)
            .is_some_and(|link| link.load_more_state.is_none() && link.load_more_error.is_none())
    });
}
