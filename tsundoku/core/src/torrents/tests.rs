use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use super::*;
use crate::rules::{ConditionJoin, DestinationSource, FolderRule, MissingValues, RuleCondition};
use crate::rules::{RuleField, RuleOperator};

const UBUNTU: &str = "e4f19cf636409b72571766c2ae89c98fc21a109d";
/// A hybrid torrent's two hashes, and a v2-only torrent's.
const HYBRID_V1: &str = "0f3cba1e5e2f7a3ed6b8a2f1b0f4c9d6e5a4b3c2";
const HYBRID_V2: &str = "9a8b7c6d5e4f30211203f4e5d6c7b8a99a8b7c6d5e4f30211203f4e5d6c7b8a9";
const V2_ONLY: &str = "caf1e1c30e81cb361b9ee167c4aa64228a7fa4fa9f6105232b28ad099f3a302e";

fn magnet(hash: &str) -> String {
    format!("magnet:?xt=urn:btih:{hash}&dn=Named+by+the+Link")
}

fn v2_magnet(sha256: &str) -> String {
    format!("magnet:?xt=urn:btmh:1220{sha256}&dn=Named+by+the+Link")
}

/// A torrent of two files, "Holiday/notes.txt" (5 bytes) and "Holiday/photos/beach.jpg" (7 bytes), with these hashes.
fn holiday(v1: Option<&str>, v2: Option<&str>) -> TorrentContents {
    TorrentContents {
        v1: v1.map(str::to_owned),
        v2: v2.map(str::to_owned),
        name: "Holiday".to_owned(),
        files: vec![
            TorrentFile {
                path: "Holiday/notes.txt".to_owned(),
                size: 5,
            },
            TorrentFile {
                path: "Holiday/photos/beach.jpg".to_owned(),
                size: 7,
            },
        ],
        private: false,
        torrent: format!("metadata of {v1:?} {v2:?}").into_bytes(),
    }
}

/// An engine whose reads answer what the test says, magnet links after the test lets them: a .torrent file by its
/// bytes (anything else isn't a torrent), a magnet link by the hash it names (a torrent of two files otherwise).
#[derive(Default)]
struct FakeEngine {
    /// The links read, in order.
    reads: Mutex<Vec<String>>,
    /// Answers to magnet links, by the hash they name.
    answers: Mutex<HashMap<String, Result<TorrentContents, TorrentError>>>,
    /// What .torrent files hold, by their bytes.
    files: Mutex<HashMap<Vec<u8>, TorrentContents>>,
    /// Reads that wait until released, by the hash they name.
    held: Mutex<HashSet<String>>,
    running: AtomicUsize,
    most_at_once: AtomicUsize,
}

impl FakeEngine {
    fn hold(&self, hash: &str) {
        lock(&self.held).insert(hash.to_owned());
    }

    fn release(&self, hash: &str) {
        lock(&self.held).remove(hash);
    }

    fn answer(&self, hash: &str, answer: Result<TorrentContents, TorrentError>) {
        lock(&self.answers).insert(hash.to_owned(), answer);
    }

    /// A .torrent file holding `contents`, which the engine reads as such.
    fn torrent_file(&self, contents: TorrentContents) -> Vec<u8> {
        let bytes = contents.torrent.clone();
        lock(&self.files).insert(bytes.clone(), contents);
        bytes
    }

    fn reads_of(&self, hash: &str) -> usize {
        lock(&self.reads)
            .iter()
            .filter(|link| link.contains(hash))
            .count()
    }
}

impl TorrentEngine for FakeEngine {
    fn read_file(&self, bytes: &[u8]) -> Result<TorrentContents, TorrentError> {
        lock(&self.files)
            .get(bytes)
            .cloned()
            .ok_or_else(|| TorrentError::NotATorrentFile {
                detail: "expected a dictionary".to_owned(),
            })
    }

    fn read_magnet(
        &self,
        link: &str,
        _wait: Duration,
        cancel: &CancelToken,
    ) -> Result<TorrentContents, TorrentError> {
        lock(&self.reads).push(link.to_owned());
        let magnet = MagnetLink::parse(link).unwrap();
        let hash = magnet.key().to_owned();
        let running = self.running.fetch_add(1, Ordering::SeqCst) + 1;
        self.most_at_once.fetch_max(running, Ordering::SeqCst);
        let answer = loop {
            if cancel.is_cancelled() {
                break Err(TorrentError::Cancelled);
            }
            if !lock(&self.held).contains(&hash) {
                break lock(&self.answers)
                    .get(&hash)
                    .cloned()
                    .unwrap_or_else(|| Ok(holiday(magnet.v1.as_deref(), magnet.v2.as_deref())));
            }
            thread::sleep(Duration::from_millis(5));
        };
        self.running.fetch_sub(1, Ordering::SeqCst);
        answer
    }
}

#[derive(Default)]
struct Listener {
    announced: Mutex<Vec<String>>,
}

impl TorrentListener for Listener {
    fn changed(&self, _torrents: &[Torrent]) {}

    fn copied_magnet_read(&self, torrent: &Torrent) {
        lock(&self.announced).push(torrent.name.clone().unwrap_or_default());
    }
}

struct Test {
    folder: tempfile::TempDir,
    database: Arc<Database>,
    settings: Arc<SettingsStore>,
    engine: Arc<FakeEngine>,
    listener: Arc<Listener>,
    torrents: Arc<Torrents>,
}

impl Test {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let database = Arc::new(Database::open_in_memory().unwrap());
        let settings = Arc::new(SettingsStore::open(folder.path().join("settings.json")).unwrap());
        let engine = Arc::new(FakeEngine::default());
        let listener = Arc::new(Listener::default());
        let torrents = open(&folder, &database, &settings, &engine, &listener);
        Self {
            folder,
            database,
            settings,
            engine,
            listener,
            torrents,
        }
    }

    /// The list as the next start opens it, from what was saved.
    fn reopened(&self) -> Arc<Torrents> {
        open(
            &self.folder,
            &self.database,
            &self.settings,
            &self.engine,
            &self.listener,
        )
    }

    fn only(&self) -> Torrent {
        let list = self.torrents.list();
        assert_eq!(list.len(), 1, "{list:?}");
        list.into_iter().next().unwrap()
    }

    fn metadata_files(&self) -> Vec<String> {
        std::fs::read_dir(self.folder.path().join("torrents"))
            .map(|entries| {
                entries
                    .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn wait_for_state(&self, id: i64, wanted: TorrentState) -> Torrent {
        wait_until(&format!("#{id} is {wanted:?}"), || {
            self.torrents
                .list()
                .iter()
                .any(|torrent| torrent.id == id && torrent.state == wanted)
        });
        self.torrents
            .list()
            .into_iter()
            .find(|torrent| torrent.id == id)
            .unwrap()
    }
}

fn open(
    folder: &tempfile::TempDir,
    database: &Arc<Database>,
    settings: &Arc<SettingsStore>,
    engine: &Arc<FakeEngine>,
    listener: &Arc<Listener>,
) -> Arc<Torrents> {
    Torrents::open(TorrentServices {
        database: Arc::clone(database),
        settings: Arc::clone(settings),
        engine: Arc::clone(engine) as Arc<dyn TorrentEngine>,
        listener: Arc::clone(listener) as Arc<dyn TorrentListener>,
        metadata_folder: folder.path().join("torrents"),
    })
    .unwrap()
}

/// Waits for something a reading thread does.
fn wait_until(what: &str, condition: impl Fn() -> bool) {
    let started = Instant::now();
    while !condition() {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "timed out waiting until {what}"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_magnet_link_gets_its_file_list_then_is_ready() {
    let test = Test::new();
    test.engine.hold(UBUNTU);
    let added = test.torrents.add_magnets(&[magnet(UBUNTU)]).unwrap();
    assert_eq!(
        added,
        AddedTorrents {
            added: 1,
            already_here: 0
        }
    );
    wait_until("its read starts", || test.engine.reads_of(UBUNTU) == 1);
    let reading = test.only();
    assert_eq!(reading.state, TorrentState::GettingFileList);
    assert_eq!(reading.name.as_deref(), Some("Named by the Link"));
    assert_eq!(reading.info_hash.as_deref(), Some(UBUNTU));
    assert!(reading.reading_since.is_some());
    assert!(reading.video.is_none() && reading.destination.is_none());

    test.engine.release(UBUNTU);
    let ready = test.wait_for_state(reading.id, TorrentState::Ready);
    assert_eq!(ready.name.as_deref(), Some("Holiday"));
    assert_eq!(ready.reading_since, None);
    let video = ready.video.unwrap();
    assert_eq!(
        (video.site.as_str(), video.video_id.as_str()),
        (SITE, UBUNTU)
    );
    assert_eq!(video.title, "Holiday");
    assert_eq!(video.url, magnet(UBUNTU));
    assert_eq!(
        video.files,
        Some(FileContents {
            count: 2,
            bytes: 12
        })
    );
    assert_eq!(
        video
            .shared_files
            .iter()
            .map(|file| (file.path.as_str(), file.size, file.picked))
            .collect::<Vec<_>>(),
        [
            ("Holiday/notes.txt", 5, true),
            ("Holiday/photos/beach.jpg", 7, true)
        ]
    );
    assert_eq!(
        test.metadata_files(),
        [format!("{UBUNTU}.torrent")],
        "its metadata is kept"
    );
    assert!(
        lock(&test.listener.announced).is_empty(),
        "only a copied link is announced"
    );
}

#[test]
fn a_failed_read_needs_attention_and_try_again_reads_it_again() {
    let test = Test::new();
    test.engine
        .answer(UBUNTU, Err(TorrentError::NoPeers { seconds: 180 }));
    test.torrents.add_magnets(&[magnet(UBUNTU)]).unwrap();
    let id = test.only().id;
    let failed = test.wait_for_state(id, TorrentState::NeedsAttention);
    assert_eq!(failed.problem, Some(TorrentError::NoPeers { seconds: 180 }));
    thread::sleep(Duration::from_millis(50));
    assert_eq!(test.engine.reads_of(UBUNTU), 1, "not read again by itself");

    test.engine.answer(UBUNTU, Ok(holiday(Some(UBUNTU), None)));
    test.torrents.try_again(id).unwrap();
    test.wait_for_state(id, TorrentState::Ready);
    assert_eq!(test.engine.reads_of(UBUNTU), 2);
    assert!(
        matches!(test.torrents.try_again(id), Err(DownloadError::WrongState)),
        "a torrent read already isn't read again"
    );
}

#[test]
fn a_torrent_added_twice_is_left_as_it_is() {
    let test = Test::new();
    let file = test
        .engine
        .torrent_file(holiday(Some(HYBRID_V1), Some(HYBRID_V2)));
    let by_file = test.torrents.add_file("Holiday.torrent", &file).unwrap();
    assert_eq!(by_file.added, 1);
    assert_eq!(
        test.torrents
            .add_magnets(&[format!("magnet:?xt=urn:btih:{}", HYBRID_V1.to_uppercase())])
            .unwrap(),
        AddedTorrents {
            added: 0,
            already_here: 1
        },
        "the same torrent by a magnet link naming its v1 hash"
    );
    assert_eq!(
        test.torrents.add_magnets(&[v2_magnet(HYBRID_V2)]).unwrap(),
        AddedTorrents {
            added: 0,
            already_here: 1
        },
        "or its v2 hash"
    );
    assert_eq!(
        test.torrents.add_file("Copy.torrent", &file).unwrap(),
        AddedTorrents {
            added: 0,
            already_here: 1
        }
    );

    test.torrents.add_magnets(&[magnet(UBUNTU)]).unwrap();
    assert_eq!(
        test.torrents
            .add_magnets(&[
                magnet(UBUNTU),
                "magnet:?xt=urn:btih:4TYZZ5RWICNXEVYXM3BK5COJR7BBUEE5".to_owned(),
                "not a magnet link".to_owned(),
            ])
            .unwrap(),
        AddedTorrents {
            added: 0,
            already_here: 2
        },
        "by its hex or base32 hash"
    );
    assert_eq!(test.torrents.list().len(), 2);
}

#[test]
fn a_v2_only_link_is_read_as_any_other() {
    let test = Test::new();
    test.torrents.add_magnets(&[v2_magnet(V2_ONLY)]).unwrap();
    let id = test.only().id;
    let torrent = test.wait_for_state(id, TorrentState::Ready);
    assert_eq!(
        torrent.info_hash.as_deref(),
        Some(V2_ONLY),
        "known by its v2 hash"
    );
    assert_eq!(torrent.v1_hash, None);
    assert_eq!(torrent.v2_hash.as_deref(), Some(V2_ONLY));
    let video = torrent.video.unwrap();
    assert_eq!(video.video_id, V2_ONLY);
    assert_eq!(test.metadata_files(), [format!("{V2_ONLY}.torrent")]);
}

#[test]
fn a_hybrid_torrent_keeps_both_hashes_whichever_named_it() {
    let test = Test::new();
    // Its magnet link names only its v2 hash; reading it gives the v1 hash too, which becomes its ID.
    test.engine
        .answer(HYBRID_V2, Ok(holiday(Some(HYBRID_V1), Some(HYBRID_V2))));
    test.torrents.add_magnets(&[v2_magnet(HYBRID_V2)]).unwrap();
    let id = test.only().id;
    let torrent = test.wait_for_state(id, TorrentState::Ready);
    assert_eq!(torrent.info_hash.as_deref(), Some(HYBRID_V1));
    assert_eq!(torrent.v1_hash.as_deref(), Some(HYBRID_V1));
    assert_eq!(torrent.v2_hash.as_deref(), Some(HYBRID_V2));
    assert_eq!(test.metadata_files(), [format!("{HYBRID_V1}.torrent")]);
    assert_eq!(
        test.torrents
            .add_magnets(&[magnet(HYBRID_V1)])
            .unwrap()
            .already_here,
        1
    );
    let reopened = test.reopened().list();
    assert_eq!(
        (
            reopened[0].v1_hash.as_deref(),
            reopened[0].v2_hash.as_deref()
        ),
        (Some(HYBRID_V1), Some(HYBRID_V2)),
        "both are kept"
    );
}

#[test]
fn two_links_to_one_hybrid_torrent_leave_one_torrent() {
    let test = Test::new();
    test.engine.hold(HYBRID_V1);
    test.engine.hold(HYBRID_V2);
    for hash in [HYBRID_V1, HYBRID_V2] {
        test.engine
            .answer(hash, Ok(holiday(Some(HYBRID_V1), Some(HYBRID_V2))));
    }
    // Neither link names the other's hash, so both are read.
    test.torrents
        .add_magnets(&[magnet(HYBRID_V1), v2_magnet(HYBRID_V2)])
        .unwrap();
    assert_eq!(test.torrents.list().len(), 2);
    test.engine.release(HYBRID_V1);
    let first = test.torrents.list()[0].id;
    test.wait_for_state(first, TorrentState::Ready);
    test.engine.release(HYBRID_V2);
    wait_until("the second leaves", || test.torrents.list().len() == 1);
    assert_eq!(test.only().id, first);
    assert_eq!(test.reopened().list().len(), 1);
}

#[test]
fn a_torrent_file_is_ready_at_once_with_its_files_to_pick() {
    let test = Test::new();
    let contents = TorrentContents {
        files: vec![
            TorrentFile {
                path: "Course/Week 1/intro.mp4".to_owned(),
                size: 1000,
            },
            TorrentFile {
                path: "Course/Week 1/slides.pdf".to_owned(),
                size: 200,
            },
            TorrentFile {
                path: "Course/Week 2/talk.mp4".to_owned(),
                size: 3000,
            },
        ],
        name: "Course".to_owned(),
        ..holiday(Some(UBUNTU), Some(V2_ONLY))
    };
    let file = test.engine.torrent_file(contents);
    test.torrents.add_file("Course.torrent", &file).unwrap();
    let torrent = test.only();
    assert_eq!(torrent.state, TorrentState::Ready);
    assert_eq!(torrent.link, None);
    let video = torrent.video.unwrap();
    assert_eq!(
        video.url,
        format!("magnet:?xt=urn:btih:{UBUNTU}&xt=urn:btmh:1220{V2_ONLY}"),
        "a link to it by both of its hashes"
    );
    assert_eq!(
        video
            .shared_files
            .iter()
            .map(|file| file.path.as_str())
            .collect::<Vec<_>>(),
        [
            "Course/Week 1/intro.mp4",
            "Course/Week 1/slides.pdf",
            "Course/Week 2/talk.mp4"
        ]
    );
    assert_eq!(
        std::fs::read(
            test.folder
                .path()
                .join("torrents")
                .join(format!("{UBUNTU}.torrent"))
        )
        .unwrap(),
        file,
        "the file is kept as it came"
    );
    assert!(lock(&test.engine.reads).is_empty(), "no peer was asked");
}

#[test]
fn a_file_that_isnt_a_torrent_needs_attention_under_its_name() {
    let test = Test::new();
    test.torrents
        .add_file("broken.torrent", b"<html>Not found</html>")
        .unwrap();
    let torrent = test.only();
    assert_eq!(torrent.state, TorrentState::NeedsAttention);
    assert_eq!(torrent.name.as_deref(), Some("broken.torrent"));
    assert_eq!(torrent.info_hash, None);
    assert!(matches!(
        torrent.problem,
        Some(TorrentError::NotATorrentFile { .. })
    ));
    assert_eq!(
        test.torrents
            .add_file("broken.torrent", b"<html>Not found</html>")
            .unwrap()
            .already_here,
        1
    );
}

#[test]
fn ticks_are_kept_across_a_reopen() {
    let test = Test::new();
    let mut contents = holiday(Some(UBUNTU), None);
    contents.files.push(TorrentFile {
        path: "Holiday/photos/sunset.jpg".to_owned(),
        size: 40,
    });
    let file = test.engine.torrent_file(contents);
    test.torrents.add_file("Holiday.torrent", &file).unwrap();
    let id = test.only().id;
    test.torrents.set_shared_files(id, &[0, 2, 9]).unwrap();
    test.torrents
        .set_rule(id, Some(" rule-7 ".to_owned()))
        .unwrap();
    let reopened = test.reopened();
    let torrent = reopened.list().into_iter().next().unwrap();
    assert_eq!(
        torrent
            .video
            .unwrap()
            .shared_files
            .iter()
            .map(|file| file.picked)
            .collect::<Vec<_>>(),
        [true, false, true]
    );
    assert_eq!(torrent.rule_id.as_deref(), Some("rule-7"));
    assert_eq!(torrent.state, TorrentState::Ready);
}

#[test]
fn a_torrent_of_one_file_has_nothing_to_pick() {
    let test = Test::new();
    let mut contents = holiday(Some(UBUNTU), None);
    contents.files.truncate(1);
    test.engine.answer(UBUNTU, Ok(contents));
    test.torrents.add_magnets(&[magnet(UBUNTU)]).unwrap();
    let id = test.only().id;
    let video = test.wait_for_state(id, TorrentState::Ready).video.unwrap();
    assert!(video.shared_files.is_empty());
    assert_eq!(video.files, Some(FileContents { count: 1, bytes: 5 }));
    assert!(matches!(
        test.torrents.set_shared_files(id, &[0]),
        Err(DownloadError::WrongState)
    ));
}

#[test]
fn a_link_being_read_when_the_list_closed_is_read_again() {
    let test = Test::new();
    test.engine.hold(UBUNTU);
    test.torrents.add_magnets(&[magnet(UBUNTU)]).unwrap();
    wait_until("its read starts", || test.engine.reads_of(UBUNTU) == 1);

    // The app closed mid-read: the next start finds it saved as being read.
    let reopened = test.reopened();
    wait_until("it's read again", || test.engine.reads_of(UBUNTU) == 2);
    test.engine.release(UBUNTU);
    wait_until("it's ready", || {
        reopened
            .list()
            .iter()
            .all(|torrent| torrent.state == TorrentState::Ready)
    });
}

#[test]
fn removing_a_torrent_stops_its_read_and_undo_reads_it_again() {
    let test = Test::new();
    test.engine.hold(UBUNTU);
    test.torrents.add_magnets(&[magnet(UBUNTU)]).unwrap();
    let id = test.only().id;
    wait_until("its read starts", || {
        test.engine.running.load(Ordering::SeqCst) == 1
    });
    assert_eq!(test.torrents.remove(&[id]).unwrap(), 1);
    wait_until("its read stops", || {
        test.engine.running.load(Ordering::SeqCst) == 0
    });
    assert!(test.torrents.list().is_empty());
    assert!(test.reopened().list().is_empty(), "gone for good");

    test.engine.release(UBUNTU);
    assert_eq!(test.torrents.restore_removed().unwrap(), 1);
    let torrent = test.wait_for_state(id, TorrentState::Ready);
    assert_eq!(torrent.id, id, "back with its own ID");
    assert_eq!(test.engine.reads_of(UBUNTU), 2);
}

#[test]
fn removing_a_torrent_deletes_its_metadata_and_undo_puts_it_back() {
    let test = Test::new();
    let file = test.engine.torrent_file(holiday(Some(UBUNTU), None));
    test.torrents.add_file("Holiday.torrent", &file).unwrap();
    let id = test.only().id;
    assert_eq!(test.metadata_files().len(), 1);
    test.torrents.remove(&[id]).unwrap();
    assert!(test.metadata_files().is_empty());
    assert_eq!(test.torrents.restore_removed().unwrap(), 1);
    assert_eq!(test.metadata_files().len(), 1);
    assert_eq!(test.only().state, TorrentState::Ready);
}

#[test]
fn several_links_are_read_at_once_and_a_slow_one_holds_up_nothing() {
    let test = Test::new();
    let hashes: Vec<String> = (0..6).map(|number| format!("{number:040x}")).collect();
    for hash in &hashes {
        test.engine.hold(hash);
    }
    let links: Vec<String> = hashes.iter().map(|hash| magnet(hash)).collect();
    test.torrents.add_magnets(&links).unwrap();
    wait_until("four reads run", || {
        test.engine.running.load(Ordering::SeqCst) == READS_AT_ONCE
    });
    thread::sleep(Duration::from_millis(50));
    assert_eq!(
        test.engine.most_at_once.load(Ordering::SeqCst),
        READS_AT_ONCE
    );
    let waiting = test
        .torrents
        .list()
        .iter()
        .filter(|torrent| torrent.reading_since.is_none())
        .count();
    assert_eq!(waiting, 2, "the others wait their turn");

    // The second answers while the first still waits for peers.
    test.engine.release(&hashes[1]);
    let second = test.torrents.list()[1].id;
    test.wait_for_state(second, TorrentState::Ready);
    assert_eq!(test.torrents.list()[0].state, TorrentState::GettingFileList);
    wait_until("the fifth starts", || test.engine.reads_of(&hashes[4]) == 1);
    for hash in &hashes {
        test.engine.release(hash);
    }
    wait_until("every one is ready", || {
        test.torrents
            .list()
            .iter()
            .all(|torrent| torrent.state == TorrentState::Ready)
    });
    wait_until("no thread is left reading", || {
        lock(&test.torrents.state).readers == 0
    });
}

#[test]
fn a_copied_link_is_read_by_itself_and_announced() {
    let test = Test::new();
    test.torrents.catch(&[magnet(UBUNTU)]).unwrap();
    let torrent = test.only();
    assert!(torrent.copied);
    test.wait_for_state(torrent.id, TorrentState::Ready);
    wait_until("it's announced", || {
        lock(&test.listener.announced).as_slice() == ["Holiday"]
    });
}

#[test]
fn the_folder_follows_the_rules() {
    let test = Test::new();
    test.torrents.add_magnets(&[magnet(UBUNTU)]).unwrap();
    let id = test.only().id;
    let torrent = test.wait_for_state(id, TorrentState::Ready);
    let download_folder = test.settings.get().downloads.resolved_folder();
    assert_eq!(
        torrent.destination.as_ref().unwrap().folder,
        download_folder.join("Torrent").display().to_string(),
        "the catch-all rule's folder for its site"
    );

    let rule = FolderRule {
        id: "torrents".to_owned(),
        name: String::new(),
        enabled: true,
        manual: false,
        conditions: vec![RuleCondition {
            field: RuleField::Site,
            operator: RuleOperator::Is,
            value: "Torrent".to_owned(),
            case_sensitive: false,
            join: ConditionJoin::All,
        }],
        join: ConditionJoin::All,
        folder: "D:\\Torrents\\{title}".to_owned(),
        file_name: String::new(),
        missing_values: MissingValues::StandIn,
        preset_id: None,
        download_right_away: None,
        unpack: None,
    };
    test.settings
        .update(|settings| settings.rules.list.push(rule))
        .unwrap();
    let destination = test.only().destination.unwrap();
    assert_eq!(destination.folder, "D:\\Torrents\\Holiday");
    assert!(matches!(
        destination.source,
        DestinationSource::Rule { number: 2 }
    ));
}
