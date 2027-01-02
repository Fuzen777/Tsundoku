use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

use super::folder::{RECYCLE_SETTLE, SETTLE};
use super::handlers::Opened;
use super::*;
use crate::history::{History, HistoryQuery};
use crate::room::{DiskSpace, DriveSpace};
use crate::rules::{ConditionJoin, DestinationSource, FolderRule, MissingValues, RuleCondition};
use crate::rules::{RuleField, RuleOperator};
use crate::settings::{
    ProxyOptions, SeedUntil, SeedingSettings, TorrentFolderSettings, TorrentHandlers,
    TorrentHealthSettings, TorrentOptions, TorrentRoot, TorrentUnfinishedSettings,
};
use crate::test_wait::wait_until;
use fuzen_launch::{FakeRegistry, Registry};

const UBUNTU: &str = "e4f19cf636409b72571766c2ae89c98fc21a109d";
/// A hybrid torrent's two hashes, and a v2-only torrent's.
const HYBRID_V1: &str = "0f3cba1e5e2f7a3ed6b8a2f1b0f4c9d6e5a4b3c2";
const HYBRID_V2: &str = "9a8b7c6d5e4f30211203f4e5d6c7b8a99a8b7c6d5e4f30211203f4e5d6c7b8a9";
const V2_ONLY: &str = "caf1e1c30e81cb361b9ee167c4aa64228a7fa4fa9f6105232b28ad099f3a302e";

/// What the engine says of a magnet link no peer answered for.
fn no_peers() -> TorrentError {
    TorrentError::NoPeers {
        seconds: 180,
        without_dht: false,
    }
}

fn magnet(hash: &str) -> String {
    format!("magnet:?xt=urn:btih:{hash}&dn=Named+by+the+Link")
}

fn v2_magnet(sha256: &str) -> String {
    format!("magnet:?xt=urn:btmh:1220{sha256}&dn=Named+by+the+Link")
}

/// A torrent of two files, "Holiday/notes.txt" (5 bytes) and "Holiday/photos/beach.jpg" (7 bytes), with these hashes.
/// Every file under a folder, by its path in it with "/", sorted.
fn files_in(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(current) = folders.pop() {
        for entry in std::fs::read_dir(current).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let inside = path.strip_prefix(folder).unwrap().to_string_lossy();
                found.push(inside.replace('\\', "/"));
            }
        }
    }
    found.sort();
    found
}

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
        trackers: vec!["udp://tracker.example.org:1337/announce".to_owned()],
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
    /// The settings it was given, each time.
    configured: Mutex<Vec<EngineSettings>>,
    /// The downloads started, in order.
    started: Mutex<Vec<TorrentJob>>,
    /// What it says of each download it has, which a test changes as it likes.
    downloads: Mutex<HashMap<i64, EngineStatus>>,
    /// Each download removed, and whether its files were let go of first, to be deleted.
    removed: Mutex<Vec<(i64, bool)>>,
    shut_down: AtomicBool,
    /// What it says of each download's files and peers.
    file_bytes: Mutex<HashMap<i64, Vec<u64>>>,
    peers: Mutex<HashMap<i64, Vec<PeerStatus>>>,
    /// Pauses, removals and asks for resume data, in order: "pause 1", "resume data [1, 2] changed only", "remove 1".
    calls: Mutex<Vec<String>>,
    /// What it says of its network, `None` as no session runs.
    network: Mutex<Option<EngineNetwork>>,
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
    fn configure(&self, settings: &EngineSettings) {
        lock(&self.configured).push(settings.clone());
    }

    fn network(&self) -> Option<EngineNetwork> {
        lock(&self.network).clone()
    }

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

    fn start(&self, job: &TorrentJob) -> Result<(), TorrentError> {
        lock(&self.started).push(job.clone());
        lock(&self.downloads).insert(job.id, fresh_status(job.id));
        Ok(())
    }

    /// As libtorrent does, its counts start over.
    fn pause(&self, id: i64) {
        lock(&self.calls).push(format!("pause {id}"));
        if let Some(status) = lock(&self.downloads).get_mut(&id) {
            *status = EngineStatus {
                phase: EnginePhase::Paused,
                done: status.done,
                wanted: status.wanted,
                ..fresh_status(id)
            };
        }
    }

    fn remove(&self, id: i64) {
        lock(&self.calls).push(format!("remove {id}"));
        lock(&self.removed).push((id, false));
        lock(&self.downloads).remove(&id);
    }

    fn release(&self, id: i64) -> Result<(), TorrentError> {
        lock(&self.calls).push(format!("release {id}"));
        lock(&self.removed).push((id, true));
        lock(&self.downloads).remove(&id);
        Ok(())
    }

    fn rename_files(&self, id: i64, file_paths: &[String]) -> Result<(), TorrentError> {
        lock(&self.calls).push(format!("rename {id} {file_paths:?}"));
        Ok(())
    }

    fn statuses(&self) -> Vec<EngineStatus> {
        lock(&self.downloads).values().cloned().collect()
    }

    fn file_progress(&self, id: i64) -> Option<Vec<u64>> {
        lock(&self.downloads)
            .contains_key(&id)
            .then(|| lock(&self.file_bytes).get(&id).cloned().unwrap_or_default())
    }

    fn peers(&self, id: i64) -> Vec<PeerStatus> {
        lock(&self.peers).get(&id).cloned().unwrap_or_default()
    }

    /// "resume of 1 at 5 done" for a download it has, 5 bytes done.
    fn resume_data(&self, ids: &[i64], changed_only: bool) -> Vec<(i64, Vec<u8>)> {
        lock(&self.calls).push(format!(
            "resume data {ids:?}{}",
            if changed_only { " changed only" } else { "" }
        ));
        let downloads = lock(&self.downloads);
        ids.iter()
            .filter_map(|id| {
                let status = downloads.get(id)?;
                Some((*id, resume_of(*id, status.done)))
            })
            .collect()
    }

    fn shut_down(&self) {
        self.shut_down.store(true, Ordering::SeqCst);
    }
}

/// The resume data the fake engine gives of a download.
fn resume_of(id: i64, done: u64) -> Vec<u8> {
    format!("resume of {id} at {done} done").into_bytes()
}

/// A download just handed to the engine: downloading, nothing moved yet.
fn fresh_status(id: i64) -> EngineStatus {
    EngineStatus {
        id,
        phase: EnginePhase::Downloading,
        done: 0,
        wanted: 0,
        download_speed: 0,
        upload_speed: 0,
        downloaded: 0,
        uploaded: 0,
        peers: 0,
        seeds: 0,
        trackers: Vec::new(),
        error: None,
        files_changed: None,
        pieces: Vec::new(),
    }
}

impl FakeEngine {
    /// Changes what it says of a download.
    fn set(&self, id: i64, change: impl FnOnce(&mut EngineStatus)) {
        change(
            lock(&self.downloads)
                .get_mut(&id)
                .expect("a download it has"),
        );
    }

    fn started_ids(&self) -> Vec<i64> {
        lock(&self.started).iter().map(|job| job.id).collect()
    }
}

/// A Recycle Bin that deletes what it's given, noting it.
#[derive(Default)]
struct FakeRecycleBin {
    recycled: Mutex<Vec<PathBuf>>,
}

impl RecycleBin for FakeRecycleBin {
    fn recycle(&self, path: &Path) -> std::io::Result<()> {
        std::fs::remove_file(path)?;
        lock(&self.recycled).push(path.to_owned());
        Ok(())
    }
}

/// Drives with as much room as a test gives them.
struct FakeDisks {
    free: Mutex<u64>,
}

impl DiskSpace for FakeDisks {
    fn free(&self, folder: &Path) -> Option<DriveSpace> {
        Some(DriveSpace {
            drive: crate::room::drive_name(folder),
            free: *lock(&self.free),
        })
    }
}

#[derive(Default)]
struct Listener {
    announced: Mutex<Vec<String>>,
    progress: Mutex<Vec<Vec<TorrentProgress>>>,
}

impl TorrentListener for Listener {
    fn changed(&self, _torrents: &[Torrent]) {}

    fn progress(&self, progress: &[TorrentProgress]) {
        lock(&self.progress).push(progress.to_vec());
    }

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
    disks: Arc<FakeDisks>,
    history: Arc<History>,
    recycle_bin: Arc<FakeRecycleBin>,
    registry: Arc<FakeRegistry>,
    torrents: Arc<Torrents>,
}

impl Test {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let database = Arc::new(Database::open_in_memory().unwrap());
        let settings = Arc::new(SettingsStore::open(folder.path().join("settings.json")).unwrap());
        let engine = Arc::new(FakeEngine::default());
        let listener = Arc::new(Listener::default());
        let disks = Arc::new(FakeDisks {
            free: Mutex::new(1 << 40),
        });
        let history = Arc::new(
            History::new(Arc::clone(&database), folder.path().join("archive.txt")).unwrap(),
        );
        let recycle_bin = Arc::new(FakeRecycleBin::default());
        let registry = Arc::new(FakeRegistry::default());
        // A download folder of the test's own, since removing with files deletes them on the disk. Unfinished torrents
        // straight into their folders and a chosen root folder by default, except where a test
        // tries them apart or checks `TorrentRoot::NotChosen`.
        settings
            .update(|settings| {
                settings.downloads.folder =
                    Some(folder.path().join("downloads").display().to_string());
                settings.torrents.unfinished.on = false;
                settings.torrents.root = TorrentRoot::DownloadFolder;
            })
            .unwrap();
        let torrents = open(&Opening {
            folder: &folder,
            database: &database,
            settings: &settings,
            engine: &engine,
            listener: &listener,
            disks: &disks,
            history: &history,
            recycle_bin: &recycle_bin,
            registry: &registry,
        });
        Self {
            folder,
            database,
            settings,
            engine,
            listener,
            disks,
            history,
            recycle_bin,
            registry,
            torrents,
        }
    }

    /// The list as the next start opens it, from what was saved.
    /// The settings the engine was given last.
    fn configured(&self) -> EngineSettings {
        lock(&self.engine.configured)
            .last()
            .cloned()
            .expect("the engine was given settings")
    }

    fn reopened(&self) -> Arc<Torrents> {
        open(&Opening {
            folder: &self.folder,
            database: &self.database,
            settings: &self.settings,
            engine: &self.engine,
            listener: &self.listener,
            disks: &self.disks,
            history: &self.history,
            recycle_bin: &self.recycle_bin,
            registry: &self.registry,
        })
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

/// What a test's torrents are opened with.
struct Opening<'a> {
    folder: &'a tempfile::TempDir,
    database: &'a Arc<Database>,
    settings: &'a Arc<SettingsStore>,
    engine: &'a Arc<FakeEngine>,
    listener: &'a Arc<Listener>,
    disks: &'a Arc<FakeDisks>,
    history: &'a Arc<History>,
    recycle_bin: &'a Arc<FakeRecycleBin>,
    registry: &'a Arc<FakeRegistry>,
}

fn open(with: &Opening<'_>) -> Arc<Torrents> {
    let Opening {
        folder,
        database,
        settings,
        engine,
        listener,
        disks,
        history,
        recycle_bin,
        registry,
    } = *with;
    Torrents::open(TorrentServices {
        database: Arc::clone(database),
        settings: Arc::clone(settings),
        history: Arc::clone(history),
        engine: Arc::clone(engine) as Arc<dyn TorrentEngine>,
        listener: Arc::clone(listener) as Arc<dyn TorrentListener>,
        metadata_folder: folder.path().join("torrents"),
        accounts_folder: folder.path().join("accounts"),
        disks: Arc::clone(disks) as Arc<dyn DiskSpace>,
        follow_every: None,
        folder_look_every: None,
        missing_look_every: None,
        recycle_bin: Arc::clone(recycle_bin) as Arc<dyn RecycleBin>,
        registry: Arc::clone(registry) as Arc<dyn Registry>,
        exe: PathBuf::from(TEST_EXE),
    })
    .unwrap()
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
    test.engine.answer(UBUNTU, Err(no_peers()));
    test.torrents.add_magnets(&[magnet(UBUNTU)]).unwrap();
    let id = test.only().id;
    let failed = test.wait_for_state(id, TorrentState::NeedsAttention);
    assert_eq!(failed.problem, Some(no_peers()));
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
    assert_eq!(
        torrent.magnet_link.as_deref().and_then(MagnetLink::parse),
        Some(MagnetLink {
            v1: Some(UBUNTU.to_owned()),
            v2: Some(V2_ONLY.to_owned()),
            name: Some("Course".to_owned()),
            trackers: vec![TRACKER.to_owned()],
        }),
        "Copy Magnet Link's: its hashes, its name and its trackers"
    );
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

    // The app closed mid-read: its read stops, and the next start finds it saved as being read.
    test.torrents.shut_down();
    wait_until("its read stops", || {
        test.engine.running.load(Ordering::SeqCst) == 0
    });
    assert_eq!(test.only().state, TorrentState::GettingFileList);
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
    assert_eq!(test.torrents.remove(&[id], false).unwrap(), 1);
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
    test.torrents.remove(&[id], false).unwrap();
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

/// A server on this PC answering web links to .torrent files: `/holiday.torrent` with a torrent the fake engine knows
/// (and `/moved.torrent` redirected there), `/page.torrent` with a page, `/huge.torrent` with more than the test's
/// limit, `/slow.torrent` too late, anything else not at all (404).
fn torrent_file_server(torrent: Vec<u8>) -> crate::hosts::test_server::TestServer {
    use crate::hosts::test_server::{Reply, TestServer};
    TestServer::start(move |request| match request.path.as_str() {
        "/holiday.torrent" => Reply::new(200, torrent.clone()),
        "/moved.torrent" => Reply::new(301, "").with("Location", "/holiday.torrent"),
        "/page.torrent" => Reply::new(200, "<html>Sign in to download</html>"),
        "/huge.torrent" => Reply::new(200, vec![b'd'; 4096]),
        "/slow.torrent" => {
            thread::sleep(Duration::from_secs(2));
            Reply::new(200, torrent.clone())
        }
        _ => Reply::new(404, "Not found"),
    })
}

/// What the tests let a fetch take.
fn test_limits() -> FetchLimits {
    FetchLimits {
        timeout: Duration::from_millis(500),
        most_bytes: 1024,
    }
}

#[test]
fn a_web_link_to_a_torrent_file_is_added_as_a_dropped_file() {
    let test = Test::new();
    let torrent = test.engine.torrent_file(holiday(Some(UBUNTU), None));
    let server = torrent_file_server(torrent.clone());
    let dead = {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        format!("http://127.0.0.1:{port}/dead.torrent")
    };
    let links = [
        server.url("/moved.torrent"),
        server.url("/page.torrent"),
        server.url("/missing.torrent"),
        server.url("/huge.torrent"),
        server.url("/slow.torrent"),
        dead,
    ];
    let fetched = test
        .torrents
        .fetch_and_add(&links, Origin::File, test_limits())
        .unwrap();
    assert_eq!(
        fetched.torrents,
        AddedTorrents {
            added: 1,
            already_here: 0
        }
    );
    assert_eq!(
        fetched.links,
        links[1..],
        "a page, a 404, an answer too large, one too late and a dead host go on as web links, in order"
    );
    let added = test.only();
    assert_eq!(added.state, TorrentState::Ready);
    assert_eq!(added.info_hash.as_deref(), Some(UBUNTU));
    assert_eq!(added.link, None, "as a dropped file");
    assert!(!added.copied);
    assert_eq!(test.metadata_files(), [format!("{UBUNTU}.torrent")]);
    assert!(lock(&test.listener.announced).is_empty());

    // The same torrent again, by its link or another.
    let again = test
        .torrents
        .fetch_and_add(
            &[server.url("/holiday.torrent")],
            Origin::File,
            test_limits(),
        )
        .unwrap();
    assert_eq!(
        again,
        FetchedTorrentLinks {
            torrents: AddedTorrents {
                added: 0,
                already_here: 1
            },
            links: Vec::new(),
        }
    );
    assert_eq!(test.torrents.list().len(), 1);
}

#[test]
fn a_copied_web_link_to_a_torrent_file_is_announced_and_started_as_a_copied_magnet_link() {
    let test = Test::new();
    test.settings
        .update(|settings| settings.adding.download_right_away = true)
        .unwrap();
    let torrent = test.engine.torrent_file(holiday(Some(UBUNTU), None));
    let server = torrent_file_server(torrent);
    let fetched = test
        .torrents
        .fetch_and_add(
            &[server.url("/holiday.torrent")],
            Origin::Copied,
            test_limits(),
        )
        .unwrap();
    assert_eq!(fetched.torrents.added, 1);
    let torrent = test.only();
    assert!(torrent.copied);
    assert_eq!(lock(&test.listener.announced).as_slice(), ["Holiday"]);
    test.wait_for_state(torrent.id, TorrentState::Downloading);

    // Pasted, it waits to be started.
    let pasted = test.engine.torrent_file(holiday(Some(&hash(1)), None));
    let server = torrent_file_server(pasted);
    test.torrents
        .fetch_and_add(
            &[server.url("/holiday.torrent")],
            Origin::File,
            test_limits(),
        )
        .unwrap();
    let pasted = test
        .torrents
        .list()
        .into_iter()
        .find(|torrent| torrent.info_hash.as_deref() == Some(hash(1).as_str()))
        .unwrap();
    thread::sleep(Duration::from_millis(50));
    assert_eq!(test.state_of(pasted.id), TorrentState::Ready);
}

/// A rule as `the_folder_follows_the_rules` makes one: a site condition and a folder.
fn the_folder_rule() -> FolderRule {
    FolderRule {
        id: "torrents".to_owned(),
        name: String::new(),
        enabled: true,
        manual: false,
        conditions: Vec::new(),
        join: ConditionJoin::All,
        folder: "D:\\Torrents\\{title}".to_owned(),
        folder_overrides: Vec::new(),
        file_name: String::new(),
        missing_values: MissingValues::StandIn,
        preset_id: None,
        download_right_away: None,
        unpack: None,
        seed: None,
        torrent_folder: None,
        take_browser: None,
        cookies_from: None,
        inspect_remote_zip: None,
    }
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
        folder_overrides: Vec::new(),
        file_name: String::new(),
        missing_values: MissingValues::StandIn,
        preset_id: None,
        download_right_away: None,
        unpack: None,
        seed: None,
        torrent_folder: None,
        take_browser: None,
        cookies_from: None,
        inspect_remote_zip: None,
    };
    test.settings
        .update(|settings| settings.rules.list.push(rule))
        .unwrap();
    let destination = test.only().destination.unwrap();
    assert_eq!(destination.folder, "D:\\Torrents\\Holiday");
    assert!(matches!(
        destination.source,
        DestinationSource::Rule { number: 3 }
    ));
}

const GB: u64 = 1 << 30;
const TRACKER: &str = "udp://tracker.example.org:1337/announce";

/// A made-up v1 hash, different for each number.
fn hash(number: u32) -> String {
    format!("{number:040x}")
}

impl Test {
    /// A torrent added as a .torrent file holding `contents`, ready at once: its ID.
    fn ready_with(&self, contents: TorrentContents) -> i64 {
        let hash = contents.id().to_owned();
        let file = self.engine.torrent_file(contents);
        self.torrents
            .add_file(&format!("{hash}.torrent"), &file)
            .unwrap();
        self.torrents
            .list()
            .iter()
            .find(|torrent| torrent.info_hash.as_deref() == Some(hash.as_str()))
            .unwrap()
            .id
    }

    /// The torrent of two files with this hash, ready: its ID.
    fn ready(&self, hash: &str) -> i64 {
        self.ready_with(holiday(Some(hash), None))
    }

    fn torrent(&self, id: i64) -> Torrent {
        self.torrents
            .list()
            .into_iter()
            .find(|torrent| torrent.id == id)
            .unwrap()
    }

    fn state_of(&self, id: i64) -> TorrentState {
        self.torrent(id).state
    }

    /// Settings → Torrents says not to seed: a torrent complete is Finished at once.
    fn dont_seed(&self) {
        self.set_seeding(SeedUntil::NotAtAll, 100, 24 * 60);
    }

    /// Settings → Torrents' stop rule.
    fn set_seeding(&self, until: SeedUntil, ratio_hundredths: u32, minutes: u32) {
        self.settings
            .update(|settings| {
                settings.torrents.seeding = SeedingSettings {
                    until,
                    ratio_hundredths,
                    minutes,
                };
            })
            .unwrap();
    }

    /// The folder the catch-all rule gives a torrent: the download folder's "Torrent".
    fn torrent_folder(&self) -> PathBuf {
        self.settings
            .get()
            .downloads
            .resolved_folder()
            .join("Torrent")
    }
}

#[test]
fn start_downloads_into_the_rules_folder_and_stops_once_complete() {
    let test = Test::new();
    test.dont_seed();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    let torrent = test.torrent(id);
    assert_eq!(torrent.state, TorrentState::Downloading);
    let folder = test.torrent_folder();
    assert_eq!(
        torrent.download_folder,
        Some(folder.display().to_string()),
        "the folder the rules gave it when it started"
    );
    let job = lock(&test.engine.started)[0].clone();
    assert_eq!(job.id, id);
    assert_eq!(job.folder, folder);
    assert_eq!(job.wanted, [true, true]);
    assert_eq!(job.trackers, [TRACKER]);
    assert_eq!(
        job.metadata,
        holiday(Some(UBUNTU), None).torrent,
        "from its kept metadata"
    );
    // The rules as they were: nothing moves.
    test.torrents.set_rule(id, None).unwrap();
    assert_eq!(test.state_of(id), TorrentState::Downloading);
    assert!(lock(&test.engine.removed).is_empty());

    let started = Instant::now();
    test.engine.set(id, |status| {
        status.done = 5;
        status.downloaded = 6;
        status.download_speed = 2;
        status.peers = 3;
        status.seeds = 1;
    });
    test.torrents.tick(started);
    let progress = lock(&test.listener.progress).last().unwrap()[0].clone();
    assert_eq!(
        (
            progress.id,
            progress.done,
            progress.wanted,
            progress.downloaded,
            progress.peers,
            progress.seeds
        ),
        (id, 5, 12, 6, 3, 1)
    );
    assert_eq!(progress.seconds_left, Some(3), "7 bytes left at 2 a second");
    assert_eq!(test.torrent(id).progress, Some(progress));

    test.engine.set(id, |status| {
        status.phase = EnginePhase::Complete;
        status.done = 12;
        status.downloaded = 13;
        status.uploaded = 4;
    });
    test.torrents.tick(started + Duration::from_secs(1));
    let finished = test.torrent(id);
    assert_eq!(finished.state, TorrentState::Finished);
    assert!(finished.finished_at.is_some());
    assert_eq!(
        lock(&test.engine.removed).as_slice(),
        [(id, false)],
        "it leaves the engine, its files kept"
    );
    let kept = finished.progress.unwrap();
    assert_eq!(
        (kept.done, kept.wanted, kept.downloaded, kept.uploaded),
        (12, 12, 13, 4)
    );
    assert_eq!(test.torrents.running_count(), 0);
    let reopened = test.reopened().list();
    assert_eq!(reopened[0].state, TorrentState::Finished);
    assert_eq!(reopened[0].progress.as_ref().unwrap().uploaded, 4);
}

#[test]
fn three_download_at_once_and_the_rest_wait_in_line() {
    let test = Test::new();
    test.dont_seed();
    let ids: Vec<i64> = (1..=5).map(|number| test.ready(&hash(number))).collect();
    for id in &ids {
        test.torrents.start(*id).unwrap();
    }
    let states: Vec<TorrentState> = ids.iter().map(|id| test.state_of(*id)).collect();
    assert_eq!(
        states,
        [
            TorrentState::Downloading,
            TorrentState::Downloading,
            TorrentState::Downloading,
            TorrentState::Waiting,
            TorrentState::Waiting
        ]
    );
    assert_eq!(test.engine.started_ids(), ids[..3]);
    assert_eq!(test.torrents.running_count(), 3);

    // One finishes: the next in line starts.
    test.engine
        .set(ids[1], |status| status.phase = EnginePhase::Complete);
    test.torrents.tick(Instant::now());
    assert_eq!(test.state_of(ids[3]), TorrentState::Downloading);
    assert_eq!(test.state_of(ids[4]), TorrentState::Waiting);

    // One stopped: the last starts.
    test.torrents.stop(ids[0]).unwrap();
    assert_eq!(test.state_of(ids[4]), TorrentState::Downloading);
    // Resumed with every turn taken, it waits in line.
    test.torrents.resume(ids[0]).unwrap();
    assert_eq!(test.state_of(ids[0]), TorrentState::Waiting);

    // At the next start the running ones go on first, and the one waiting still waits.
    let reopened = test.reopened();
    let states: Vec<TorrentState> = reopened
        .list()
        .iter()
        .map(|torrent| torrent.state)
        .collect();
    assert_eq!(
        states,
        [
            TorrentState::Waiting,
            TorrentState::Finished,
            TorrentState::Downloading,
            TorrentState::Downloading,
            TorrentState::Downloading
        ]
    );
}

#[test]
fn stop_keeps_what_it_downloaded_and_resume_goes_on() {
    let test = Test::new();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    test.engine.set(id, |status| {
        status.done = 4;
        status.downloaded = 100;
        status.uploaded = 10;
        status.download_speed = 50;
    });
    test.torrents.tick(Instant::now());
    // More came since the last look.
    test.engine.set(id, |status| status.downloaded = 120);
    test.torrents.stop(id).unwrap();
    let stopped = test.torrent(id);
    assert_eq!(stopped.state, TorrentState::Stopped);
    let kept = stopped.progress.unwrap();
    assert_eq!(
        (
            kept.done,
            kept.downloaded,
            kept.uploaded,
            kept.download_speed
        ),
        (4, 120, 10, 0)
    );
    assert_eq!(test.engine.statuses()[0].phase, EnginePhase::Paused);
    assert!(matches!(
        test.torrents.stop(id),
        Err(DownloadError::WrongState)
    ));

    test.torrents.resume(id).unwrap();
    assert_eq!(test.state_of(id), TorrentState::Downloading);
    assert_eq!(
        lock(&test.engine.removed).as_slice(),
        [(id, false)],
        "taken out of the engine, its files kept"
    );
    assert_eq!(
        test.engine.started_ids(),
        [id, id],
        "and started again from what was kept at Stop"
    );
    assert_eq!(
        lock(&test.engine.started)[1].resume_data,
        Some(resume_of(id, 4))
    );
    // The engine's count started over.
    test.engine.set(id, |status| status.downloaded = 30);
    test.torrents.tick(Instant::now());
    assert_eq!(test.torrent(id).progress.unwrap().downloaded, 150);
}

#[test]
fn one_downloading_when_the_app_closed_goes_on_at_the_next_start() {
    let test = Test::new();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    test.engine.set(id, |status| {
        status.done = 7;
        status.downloaded = 70;
    });
    test.torrents.tick(Instant::now());
    test.engine.set(id, |status| status.downloaded = 80);
    test.torrents.shut_down();
    assert!(test.engine.shut_down.load(Ordering::SeqCst));
    assert_eq!(
        lock(&test.engine.calls).as_slice(),
        [format!("pause {id}"), format!("resume data [{id}]")],
        "paused, then its resume data kept, before the engine ends"
    );
    assert!(test.metadata_files().contains(&format!("{UBUNTU}.resume")));

    let reopened = test.reopened();
    let torrent = reopened.list().into_iter().next().unwrap();
    assert_eq!(torrent.state, TorrentState::Downloading);
    let kept = torrent.progress.unwrap();
    assert_eq!((kept.done, kept.downloaded), (7, 80));
    assert_eq!(
        test.engine.started_ids(),
        [id, id],
        "handed to the engine again by itself"
    );
    assert_eq!(
        lock(&test.engine.started)[1].resume_data,
        Some(resume_of(id, 7)),
        "from its resume data: it goes on without a check"
    );
}

#[test]
fn stop_keeps_its_resume_data_and_the_next_start_goes_on_from_it() {
    let test = Test::new();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    assert_eq!(
        lock(&test.engine.started)[0].resume_data,
        None,
        "nothing kept the first time"
    );
    test.engine.set(id, |status| status.done = 9);
    test.torrents.stop(id).unwrap();
    assert_eq!(
        lock(&test.engine.calls).as_slice(),
        [format!("pause {id}"), format!("resume data [{id}]")]
    );
    let mut kept = test.metadata_files();
    kept.sort();
    assert_eq!(
        kept,
        [format!("{UBUNTU}.resume"), format!("{UBUNTU}.torrent")]
    );

    // Stopped when the app closed, it's started again from what was kept at Stop.
    test.torrents.shut_down();
    let reopened = test.reopened();
    reopened.resume(id).unwrap();
    assert_eq!(
        lock(&test.engine.started)[1].resume_data,
        Some(resume_of(id, 9))
    );
}

#[test]
fn resume_data_and_counts_are_kept_every_minute_so_a_crash_loses_little() {
    let test = Test::new();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    let started = Instant::now();
    test.engine.set(id, |status| {
        status.done = 3;
        status.downloaded = 30;
    });
    test.torrents.tick(started + Duration::from_secs(30));
    assert!(
        lock(&test.engine.calls).is_empty(),
        "nothing yet: {:?}",
        lock(&test.engine.calls)
    );
    test.engine.set(id, |status| {
        status.done = 5;
        status.downloaded = 50;
    });
    test.torrents
        .tick(started + RESUME_DATA_EVERY + Duration::from_secs(1));
    assert_eq!(
        lock(&test.engine.calls).as_slice(),
        [format!("resume data [{id}] changed only")]
    );
    test.engine.set(id, |status| {
        status.done = 8;
        status.downloaded = 80;
    });
    test.torrents
        .tick(started + RESUME_DATA_EVERY + Duration::from_secs(2));
    assert_eq!(lock(&test.engine.calls).len(), 1, "once a minute");

    // The app ends without closing: the next start has what was kept a minute ago.
    let reopened = test.reopened();
    let torrent = reopened.list().into_iter().next().unwrap();
    assert_eq!(torrent.state, TorrentState::Downloading);
    let kept = torrent.progress.unwrap();
    assert_eq!((kept.done, kept.downloaded), (5, 50));
    assert_eq!(
        lock(&test.engine.started)[1].resume_data,
        Some(resume_of(id, 5))
    );
}

#[test]
fn a_finished_torrent_keeps_its_resume_data_before_it_leaves_the_engine() {
    let test = Test::new();
    test.dont_seed();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    test.engine.set(id, |status| {
        status.phase = EnginePhase::Complete;
        status.done = 12;
    });
    test.torrents.tick(Instant::now());
    assert_eq!(test.state_of(id), TorrentState::Finished);
    assert_eq!(
        lock(&test.engine.calls).as_slice(),
        [format!("resume data [{id}]"), format!("remove {id}")]
    );
    assert!(test.metadata_files().contains(&format!("{UBUNTU}.resume")));
}

#[test]
fn remove_keeps_its_resume_data_for_undo_and_remove_with_files_forgets_it() {
    let test = Test::new();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    test.engine.set(id, |status| status.done = 4);
    test.torrents.remove(&[id], false).unwrap();
    assert_eq!(
        lock(&test.engine.calls).as_slice(),
        [
            format!("pause {id}"),
            format!("resume data [{id}]"),
            format!("remove {id}")
        ],
        "what the engine says of it is asked before it leaves"
    );
    assert!(test.metadata_files().is_empty());
    test.torrents.restore_removed().unwrap();
    let mut kept = test.metadata_files();
    kept.sort();
    assert_eq!(
        kept,
        [format!("{UBUNTU}.resume"), format!("{UBUNTU}.torrent")]
    );
    test.torrents.resume(id).unwrap();
    assert_eq!(
        lock(&test.engine.started)[1].resume_data,
        Some(resume_of(id, 4)),
        "Undo puts it back where it was"
    );

    test.torrents.remove(&[id], true).unwrap();
    assert!(test.metadata_files().is_empty());
    assert_eq!(test.torrents.restore_removed().unwrap(), 0);
}

#[test]
fn files_changed_since_it_last_ran_are_said_and_what_it_had_shows_meanwhile() {
    let test = Test::new();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    test.engine.set(id, |status| status.done = 6);
    test.torrents.stop(id).unwrap();
    test.torrents.resume(id).unwrap();
    // While the engine looks at its resume data, what it has isn't known: it keeps what it had.
    test.engine.set(id, |status| {
        status.phase = EnginePhase::Starting;
        status.done = 0;
    });
    test.torrents.tick(Instant::now());
    let starting = test.torrent(id);
    assert_eq!(starting.state, TorrentState::Downloading);
    assert_eq!(starting.progress.unwrap().done, 6);
    assert_eq!(starting.files_changed, None);

    // Its files changed meanwhile: the engine checks them again, and says why.
    test.engine.set(id, |status| {
        status.phase = EnginePhase::Checking { fraction: 0.5 };
        status.files_changed = Some("Holiday/notes.txt: another size than it had".to_owned());
    });
    test.torrents.tick(Instant::now());
    let checking = test.torrent(id);
    assert_eq!(checking.state, TorrentState::Checking);
    assert_eq!(
        checking.files_changed.as_deref(),
        Some("Holiday/notes.txt: another size than it had")
    );
    test.engine.set(id, |status| {
        status.phase = EnginePhase::Downloading;
        status.done = 2;
    });
    test.torrents.tick(Instant::now());
    let found = test.torrent(id);
    assert_eq!(found.progress.unwrap().done, 2, "what it found");
    assert!(
        found.files_changed.is_some(),
        "still said while the app runs"
    );
}

#[test]
fn remove_keeps_its_files_unless_asked_and_undo_brings_it_back_stopped() {
    let test = Test::new();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    assert_eq!(test.torrents.remove(&[id], false).unwrap(), 1);
    assert_eq!(lock(&test.engine.removed).as_slice(), [(id, false)]);
    assert!(test.torrents.list().is_empty());
    assert_eq!(test.torrents.restore_removed().unwrap(), 1);
    assert_eq!(test.state_of(id), TorrentState::Stopped);
    test.torrents.resume(id).unwrap();
    assert_eq!(test.engine.started_ids(), [id, id]);

    assert_eq!(test.torrents.remove(&[id], true).unwrap(), 1);
    assert_eq!(
        lock(&test.engine.removed).last(),
        Some(&(id, true)),
        "the engine lets go of its files"
    );
    assert_eq!(
        test.torrents.restore_removed().unwrap(),
        0,
        "nothing for Undo to put back"
    );
    assert!(test.metadata_files().is_empty());
}

#[test]
fn remove_with_files_deletes_those_of_a_torrent_the_engine_no_longer_has() {
    let test = Test::new();
    test.dont_seed();
    let finished = test.ready(&hash(1));
    test.torrents.start(finished).unwrap();
    test.engine
        .set(finished, |status| status.phase = EnginePhase::Complete);
    test.torrents.tick(Instant::now());
    assert_eq!(test.state_of(finished), TorrentState::Finished);
    let never_started = test.ready(&hash(2));
    let folder = test.torrent_folder();
    test.write_holiday(&folder);
    std::fs::write(folder.join("Holiday").join("mine.txt"), b"mine").unwrap();

    test.torrents
        .remove(&[finished, never_started], true)
        .unwrap();
    assert_eq!(
        files_in(&folder),
        ["Holiday/mine.txt"],
        "its files go, and nothing else"
    );
    assert!(test.torrents.list().is_empty());
}

#[test]
fn a_torrent_without_room_waits_while_others_go_on() {
    let test = Test::new();
    *lock(&test.disks.free) = GB;
    let mut big = holiday(Some(&hash(1)), None);
    big.files[1].size = 5 * GB;
    let big = test.ready_with(big);
    let small = test.ready(&hash(2));
    test.torrents.start(big).unwrap();
    test.torrents.start(small).unwrap();
    let held = test.torrent(big);
    assert_eq!(held.state, TorrentState::Waiting);
    match held.hold {
        Some(Hold::NotEnoughRoom {
            free,
            needed,
            others,
            ..
        }) => {
            assert_eq!(free, GB);
            assert!(needed > 5 * GB, "with a margin");
            assert_eq!(others, 0);
        }
        other => panic!("held for {other:?}"),
    }
    assert_eq!(
        test.state_of(small),
        TorrentState::Downloading,
        "a smaller one goes ahead"
    );
    assert!(!test.engine.started_ids().contains(&big));

    *lock(&test.disks.free) = 100 * GB;
    test.torrents.check_room_again();
    let started = test.torrent(big);
    assert_eq!(started.state, TorrentState::Downloading);
    assert_eq!(started.hold, None);
}

#[test]
fn nothing_moving_for_a_minute_is_stalled_until_something_moves() {
    let test = Test::new();
    let id = test.ready(UBUNTU);
    let started = Instant::now();
    test.torrents.start(id).unwrap();
    let stalled_at = |seconds: u64| {
        test.torrents.tick(started + Duration::from_secs(seconds));
        test.torrent(id).progress.unwrap().stalled
    };
    assert!(!stalled_at(30));
    assert!(stalled_at(61), "a minute without peers");
    assert_eq!(
        test.state_of(id),
        TorrentState::Downloading,
        "a wait, not a failure"
    );
    test.engine.set(id, |status| status.downloaded = 1);
    assert!(!stalled_at(62), "something moved");
    assert!(!stalled_at(100));
    assert!(stalled_at(123));
    // An upload is something moving too.
    test.engine.set(id, |status| status.uploaded = 1);
    assert!(!stalled_at(124));
}

#[test]
fn a_downloads_health_follows_its_speed_and_peers_for_as_long_as_set() {
    let test = Test::new();
    let id = test.ready(UBUNTU);
    let started = Instant::now();
    test.torrents.start(id).unwrap();
    let health_at = |seconds: u64| {
        test.torrents.tick(started + Duration::from_secs(seconds));
        test.torrent(id).progress.unwrap().health
    };
    assert_eq!(health_at(30), None, "not known yet");
    assert_eq!(
        health_at(61),
        Some(TorrentHealth::NoPeers),
        "a minute without peers"
    );
    test.engine.set(id, |status| {
        status.peers = 3;
        status.download_speed = 20 * 1024;
    });
    assert_eq!(
        health_at(62),
        Some(TorrentHealth::Slow),
        "peers, but slower than 50 KB/s since it started"
    );
    test.engine
        .set(id, |status| status.download_speed = 80 * 1024);
    assert_eq!(health_at(63), Some(TorrentHealth::Good), "at once");
    test.engine
        .set(id, |status| status.download_speed = 10 * 1024);
    assert_eq!(health_at(100), Some(TorrentHealth::Good), "as it was");
    assert_eq!(health_at(159), Some(TorrentHealth::Good));
    assert_eq!(health_at(161), Some(TorrentHealth::Slow));
    test.engine.set(id, |status| status.peers = 0);
    assert_eq!(health_at(170), Some(TorrentHealth::Slow), "as it was");
    assert_eq!(health_at(231), Some(TorrentHealth::NoPeers));

    // Settings → Torrents' speed and time apply at the next look.
    let options = test.torrents.options();
    test.torrents
        .save_options(TorrentOptions {
            health: TorrentHealthSettings {
                slow_below: 5 * 1024,
                slow_for_seconds: 30,
            },
            ..options.clone()
        })
        .unwrap();
    test.engine.set(id, |status| status.peers = 2);
    assert_eq!(
        health_at(232),
        Some(TorrentHealth::Good),
        "10 KB/s is enough"
    );
    test.engine.set(id, |status| status.download_speed = 0);
    assert_eq!(health_at(240), Some(TorrentHealth::Good));
    assert_eq!(health_at(269), Some(TorrentHealth::Good));
    assert_eq!(health_at(271), Some(TorrentHealth::Slow), "30 seconds");
    for (health, setting) in [
        (
            TorrentHealthSettings {
                slow_below: 0,
                slow_for_seconds: 60,
            },
            "slowBelow",
        ),
        (
            TorrentHealthSettings {
                slow_below: 1024,
                slow_for_seconds: 5,
            },
            "slowForSeconds",
        ),
    ] {
        let refused = test.torrents.save_options(TorrentOptions {
            health,
            ..options.clone()
        });
        assert!(
            matches!(
                refused,
                Err(DownloadError::InvalidTorrentSetting { setting: ref refused }) if refused == setting
            ),
            "{refused:?}"
        );
    }

    test.torrents.stop(id).unwrap();
    assert_eq!(
        test.torrent(id).progress.unwrap().health,
        None,
        "only while it downloads"
    );
}

#[test]
fn a_downloads_pieces_are_drawn_in_cells_only_while_it_downloads() {
    use EnginePiece::{Had, Missing, Unavailable};
    let test = Test::new();
    let id = test.ready(UBUNTU);
    let started = Instant::now();
    test.torrents.start(id).unwrap();
    test.engine.set(id, |status| {
        status.pieces = vec![Had, Had, Had, Missing, Had, Missing, Missing, Unavailable];
    });
    test.torrents.tick(started + Duration::from_secs(1));
    assert_eq!(
        test.torrent(id).progress.unwrap().pieces.as_deref(),
        Some("hhhmhmmu"),
        "one cell a piece, fewer than the cells"
    );
    test.torrents.stop(id).unwrap();
    assert_eq!(test.torrent(id).progress.unwrap().pieces, None, "paused");
}

#[test]
fn a_piece_map_groups_pieces_and_shows_those_nobody_has() {
    use EnginePiece::{Had, Missing, NotWanted, Unavailable};
    let pieces = [
        Had,
        Had, // all had
        Had,
        Missing, // some
        Missing,
        Missing, // none
        Had,
        Unavailable, // one nobody has, whatever else
        NotWanted,
        NotWanted, // left out
        NotWanted,
        Had, // left out pieces don't count
    ];
    assert_eq!(downloading::piece_map(&pieces, 6), "hpmu-h");
    assert_eq!(downloading::piece_map(&pieces, 100), "hhhmmmhu---h");
    assert_eq!(downloading::piece_map(&pieces, 1), "u");
    assert_eq!(downloading::piece_map(&[], 6), "-", "no pieces known yet");
    // An uneven split: 7 pieces in 3 cells take 2, 2 and 3.
    assert_eq!(
        downloading::piece_map(&[Had, Had, Missing, Missing, Had, Had, Had], 3),
        "hmh"
    );
}

#[test]
fn a_trackers_refusal_with_nothing_else_coming_is_a_warning_and_it_keeps_trying() {
    let test = Test::new();
    let id = test.ready(UBUNTU);
    let started = Instant::now();
    test.torrents.start(id).unwrap();
    let refused = TrackerStatus {
        url: TRACKER.to_owned(),
        answer: TrackerAnswer::Refused {
            message: "unregistered torrent".to_owned(),
        },
    };
    let working = TrackerStatus {
        url: "https://tracker.example.net/announce".to_owned(),
        answer: TrackerAnswer::Working { peers: 0 },
    };
    test.engine.set(id, |status| {
        status.trackers = vec![refused.clone(), working.clone()];
    });
    test.torrents.tick(started + Duration::from_secs(10));
    test.torrents.tick(started + Duration::from_secs(61));
    assert_eq!(
        test.state_of(id),
        TorrentState::Downloading,
        "another tracker works: only stalled"
    );

    test.engine
        .set(id, |status| status.trackers = vec![refused.clone()]);
    test.torrents.tick(started + Duration::from_secs(62));
    let warned = test.torrent(id);
    assert_eq!(
        (warned.state, warned.problem),
        (TorrentState::Downloading, None)
    );
    assert_eq!(
        warned.progress.unwrap().refused,
        Some(TorrentError::TrackerRefused {
            tracker: TRACKER.to_owned(),
            message: "unregistered torrent".to_owned()
        })
    );
    assert_eq!(test.engine.statuses()[0].phase, EnginePhase::Downloading);
    assert_eq!(test.engine.started_ids(), [id], "it never left the engine");

    test.engine.set(id, |status| status.downloaded = 5);
    test.torrents.tick(started + Duration::from_secs(63));
    assert_eq!(
        test.torrent(id).progress.unwrap().refused,
        None,
        "a seed came back"
    );
}

#[test]
fn one_a_refusal_stopped_before_0_5_1_goes_on() {
    let test = Test::new();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    {
        let mut state = lock(&test.torrents.state);
        let entry = state
            .entries
            .iter_mut()
            .find(|entry| entry.id == id)
            .unwrap();
        entry.state = TorrentState::NeedsAttention;
        entry.problem = Some(TorrentError::TrackerRefused {
            tracker: TRACKER.to_owned(),
            message: "unregistered torrent".to_owned(),
        });
        test.torrents.store.update(entry).unwrap();
    }
    let torrent = test.reopened().list().into_iter().next().unwrap();
    assert_eq!(
        (torrent.state, torrent.problem),
        (TorrentState::Downloading, None)
    );
}

#[test]
fn an_engine_error_needs_attention_and_try_again_goes_on() {
    let test = Test::new();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    test.engine.set(id, |status| {
        status.error = Some("There is not enough space on the disk.".to_owned());
    });
    test.torrents.tick(Instant::now());
    let failed = test.torrent(id);
    assert_eq!(failed.state, TorrentState::NeedsAttention);
    assert_eq!(
        failed.problem,
        Some(TorrentError::Download {
            detail: "There is not enough space on the disk.".to_owned()
        })
    );
    test.torrents.try_again(id).unwrap();
    assert_eq!(test.state_of(id), TorrentState::Downloading);
    assert_eq!(test.engine.statuses()[0].error, None);
    assert_eq!(test.engine.started_ids(), [id, id]);
}

#[test]
fn only_the_files_picked_are_taken_and_counted() {
    let test = Test::new();
    let id = test.ready(UBUNTU);
    test.torrents.set_shared_files(id, &[1]).unwrap();
    test.torrents.start(id).unwrap();
    assert_eq!(lock(&test.engine.started)[0].wanted, [false, true]);
    test.engine.set(id, |status| status.done = 7);
    test.torrents.tick(Instant::now());
    let progress = test.torrent(id).progress.unwrap();
    assert_eq!((progress.done, progress.wanted), (7, 7));
    assert!(
        matches!(
            test.torrents.set_shared_files(id, &[0, 1]),
            Err(DownloadError::WrongState)
        ),
        "its ticks stay once started"
    );

    let nothing = test.ready(&hash(9));
    test.torrents.set_shared_files(nothing, &[]).unwrap();
    assert!(matches!(
        test.torrents.start(nothing),
        Err(DownloadError::NothingPicked)
    ));
}

#[test]
fn the_port_is_picked_the_first_time_and_kept() {
    let test = Test::new();
    assert_eq!(test.settings.get().torrents.port, None);
    let first = test.ready(&hash(1));
    assert!(
        lock(&test.engine.configured).is_empty(),
        "a .torrent file is read without the engine's session"
    );
    test.torrents.start(first).unwrap();
    let configured = lock(&test.engine.configured).clone();
    assert_eq!(configured.len(), 1);
    let port = configured[0].port;
    assert!((20_000..=49_151).contains(&port), "{port}");
    assert_eq!(
        configured[0],
        EngineSettings {
            port,
            port_forwarding: true,
            dht: true,
            local_discovery: true,
            download_limit: None,
            upload_limit: None,
            peers_per_torrent: None,
            require_encryption: false,
            proxy: None,
        },
        "the plan's starting values, as before Settings → Torrents had them"
    );
    assert_eq!(test.settings.get().torrents.port, Some(port));

    let reopened = test.reopened();
    let file = test.engine.torrent_file(holiday(Some(&hash(2)), None));
    reopened.add_file("second.torrent", &file).unwrap();
    let second = reopened
        .list()
        .into_iter()
        .find(|torrent| torrent.state == TorrentState::Ready)
        .unwrap()
        .id;
    reopened.start(second).unwrap();
    assert_eq!(lock(&test.engine.configured)[1].port, port, "kept");
}

#[test]
fn a_magnet_links_trackers_are_kept_with_it() {
    let test = Test::new();
    let link = format!(
        "{}&tr={}",
        magnet(UBUNTU),
        "udp%3A%2F%2Ftracker.example.com%3A80"
    );
    test.torrents.add_magnets(&[link]).unwrap();
    let id = test.only().id;
    let torrent = test.wait_for_state(id, TorrentState::Ready);
    assert_eq!(
        torrent
            .trackers
            .iter()
            .map(|tracker| (tracker.url.as_str(), tracker.name.as_str()))
            .collect::<Vec<_>>(),
        [
            ("udp://tracker.example.com:80", "tracker.example.com"),
            (TRACKER, "tracker.example.org")
        ],
        "the link's, then the torrent's, each named by its host"
    );
    assert_eq!(test.reopened().list()[0].trackers, torrent.trackers);
}

#[test]
fn a_tracker_without_a_host_is_named_by_its_address() {
    assert_eq!(
        TorrentTracker::of("udp://:80"),
        TorrentTracker {
            url: "udp://:80".to_owned(),
            name: "udp://:80".to_owned()
        }
    );
    assert_eq!(
        TorrentTracker::of("https://[2001:db8::1]:443/announce?passkey=x").name,
        "2001:db8::1"
    );
}

#[test]
fn start_pressed_while_its_file_list_is_read_starts_it_once_read() {
    let test = Test::new();
    test.engine.hold(UBUNTU);
    test.torrents.add_magnets(&[magnet(UBUNTU)]).unwrap();
    let id = test.only().id;
    test.torrents.start(id).unwrap();
    let reading = test.torrent(id);
    assert_eq!(reading.state, TorrentState::GettingFileList);
    assert!(reading.start_when_read, "remembered");
    assert!(
        test.reopened().list()[0].start_when_read,
        "across a restart too"
    );
    test.engine.release(UBUNTU);
    wait_until("it starts once read", || {
        test.torrents
            .list()
            .iter()
            .any(|torrent| torrent.id == id && torrent.state == TorrentState::Downloading)
    });
    assert!(!test.torrent(id).start_when_read);
}

#[test]
fn download_right_away_starts_a_copied_or_sent_torrent_once_read() {
    let test = Test::new();
    // Off: a copied one waits to be started.
    test.torrents.catch(&[magnet(&hash(1))]).unwrap();
    let waits = test.only().id;
    test.wait_for_state(waits, TorrentState::Ready);

    test.settings
        .update(|settings| settings.adding.download_right_away = true)
        .unwrap();
    test.torrents.catch(&[magnet(&hash(2))]).unwrap();
    test.torrents.add_sent(&[magnet(&hash(3))]).unwrap();
    test.torrents.add_magnets(&[magnet(&hash(4))]).unwrap();
    let id_of = |hash: &str| {
        test.torrents
            .list()
            .into_iter()
            .find(|torrent| torrent.info_hash.as_deref() == Some(hash))
            .unwrap()
            .id
    };
    let (copied, sent, pasted) = (id_of(&hash(2)), id_of(&hash(3)), id_of(&hash(4)));
    test.wait_for_state(copied, TorrentState::Downloading);
    test.wait_for_state(sent, TorrentState::Downloading);
    test.wait_for_state(pasted, TorrentState::Ready);
    assert_eq!(
        test.reopened()
            .list()
            .iter()
            .find(|torrent| torrent.id == sent)
            .map(|torrent| torrent.copied),
        Some(false)
    );

    // A rule's word wins over Settings': off for torrents.
    let mut no = FolderRule {
        conditions: vec![RuleCondition {
            field: RuleField::Source,
            operator: RuleOperator::Is,
            value: "torrent".to_owned(),
            case_sensitive: false,
            join: ConditionJoin::All,
        }],
        download_right_away: Some(false),
        ..the_folder_rule()
    };
    no.folder = String::new();
    test.settings
        .update(|settings| settings.rules.list.push(no))
        .unwrap();
    test.torrents.catch(&[magnet(&hash(5))]).unwrap();
    test.wait_for_state(id_of(&hash(5)), TorrentState::Ready);
}

#[test]
fn one_the_history_has_waits_to_be_started_whatever_says_so() {
    let test = Test::new();
    let (id, _) = finished_course(&test);
    wait_until("it's in the history", || {
        test.torrent(id).last_download.is_some()
    });
    wait_until("its finishing ends", || {
        lock(&test.torrents.state).finishing.is_empty()
    });
    test.torrents.remove(&[id], false).unwrap();
    test.settings
        .update(|settings| settings.adding.download_right_away = true)
        .unwrap();
    test.torrents.catch(&[magnet(UBUNTU)]).unwrap();
    let again = test.only().id;
    let ready = test.wait_for_state(again, TorrentState::Ready);
    assert!(ready.last_download.is_some());
    thread::sleep(Duration::from_millis(50));
    assert_eq!(
        test.state_of(again),
        TorrentState::Ready,
        "Download Again is the user's"
    );

    // So is Start pressed while it was read, before it was known to be in the history.
    test.torrents.remove(&[again], false).unwrap();
    test.engine.hold(UBUNTU);
    test.torrents.add_magnets(&[magnet(UBUNTU)]).unwrap();
    let pressed = test.only().id;
    test.torrents.start(pressed).unwrap();
    test.engine.release(UBUNTU);
    let ready = test.wait_for_state(pressed, TorrentState::Ready);
    assert!(ready.last_download.is_some());
    thread::sleep(Duration::from_millis(50));
    assert_eq!(test.state_of(pressed), TorrentState::Ready);
    assert!(
        !test.torrent(pressed).start_when_read,
        "spent, so Start isn't remembered past it"
    );
}

#[test]
fn the_details_show_each_files_progress_the_peers_and_the_trackers() {
    let test = Test::new();
    test.dont_seed();
    let mut contents = holiday(Some(UBUNTU), None);
    contents.files.push(TorrentFile {
        path: "Holiday/photos/sunset.jpg".to_owned(),
        size: 40,
    });
    let id = test.ready_with(contents);
    let before = test.torrents.details(id).unwrap();
    assert_eq!(
        before
            .files
            .iter()
            .map(|file| (file.path.as_str(), file.done))
            .collect::<Vec<_>>(),
        [
            ("Holiday/notes.txt", None),
            ("Holiday/photos/beach.jpg", None),
            ("Holiday/photos/sunset.jpg", None)
        ],
        "nothing known before it starts"
    );
    assert_eq!(
        before.trackers,
        [TrackerStatus {
            url: TRACKER.to_owned(),
            answer: TrackerAnswer::NotYet
        }]
    );

    test.torrents.set_shared_files(id, &[0, 2]).unwrap();
    test.torrents.start(id).unwrap();
    // A piece shared with the file left out: the engine counts some of it, the details never do.
    lock(&test.engine.file_bytes).insert(id, vec![5, 3, 99]);
    let peer = PeerStatus {
        address: "203.0.113.7:51413".to_owned(),
        client: "qBittorrent 5.1.0".to_owned(),
        download_speed: 2048,
        upload_speed: 0,
        progress: 1.0,
    };
    lock(&test.engine.peers).insert(id, vec![peer.clone()]);
    test.engine.set(id, |status| {
        status.trackers = vec![TrackerStatus {
            url: TRACKER.to_owned(),
            answer: TrackerAnswer::Working { peers: 50 },
        }];
    });
    test.torrents.tick(Instant::now());
    let running = test.torrents.details(id).unwrap();
    assert_eq!(
        running
            .files
            .iter()
            .map(|file| (file.picked, file.done))
            .collect::<Vec<_>>(),
        [(true, Some(5)), (false, None), (true, Some(40))],
        "a file left out never shows as downloaded, and none shows more than its size"
    );
    assert_eq!(running.peers, [peer]);
    assert_eq!(
        running.trackers[0].answer,
        TrackerAnswer::Working { peers: 50 }
    );

    test.engine
        .set(id, |status| status.phase = EnginePhase::Complete);
    test.torrents.tick(Instant::now());
    let finished = test.torrents.details(id).unwrap();
    assert_eq!(
        finished
            .files
            .iter()
            .map(|file| file.done)
            .collect::<Vec<_>>(),
        [Some(5), None, Some(40)],
        "whole once finished"
    );
    assert!(finished.peers.is_empty());
    assert!(matches!(
        test.torrents.details(999),
        Err(DownloadError::NotFound)
    ));
}

/// A torrent of three files, the second left out, finished: the folder its files went to.
fn finished_course(test: &Test) -> (i64, TorrentContents) {
    let mut contents = holiday(Some(UBUNTU), None);
    contents.files.push(TorrentFile {
        path: "Holiday/photos/sunset.jpg".to_owned(),
        size: 40,
    });
    let id = test.ready_with(contents.clone());
    test.torrents.set_shared_files(id, &[0, 2]).unwrap();
    test.torrents.start(id).unwrap();
    test.engine
        .set(id, |status| status.phase = EnginePhase::Complete);
    test.torrents.tick(Instant::now());
    (id, contents)
}

#[test]
fn a_finished_torrent_goes_in_the_history_and_one_added_again_says_so() {
    let test = Test::new();
    let (id, contents) = finished_course(&test);
    wait_until("it's in the history", || {
        test.torrent(id).last_download.is_some()
    });
    let past = test.torrent(id).last_download.unwrap();
    assert_eq!(past.file_count, 2, "the files picked");
    assert_eq!(past.preset, "");
    let folder = test.torrent_folder();
    assert_eq!(
        test.history
            .files_of(past.id)
            .unwrap()
            .iter()
            .map(|file| file.path.clone())
            .collect::<Vec<_>>(),
        [
            folder
                .join("Holiday")
                .join("notes.txt")
                .display()
                .to_string(),
            folder
                .join("Holiday")
                .join("photos")
                .join("sunset.jpg")
                .display()
                .to_string()
        ]
    );
    wait_until("its finishing ends", || {
        lock(&test.torrents.state).finishing.is_empty()
    });

    // Added again once removed: Downloaded Before, with only the file left out then ticked.
    test.torrents.remove(&[id], false).unwrap();
    let again = test.ready_with(contents);
    let torrent = test.torrent(again);
    assert_eq!(
        torrent.last_download.as_ref().map(|past| past.id),
        Some(past.id)
    );
    assert_eq!(
        torrent
            .video
            .unwrap()
            .shared_files
            .iter()
            .map(|file| file.picked)
            .collect::<Vec<_>>(),
        [false, true, false]
    );
}

#[test]
fn one_finished_as_the_app_closed_gets_its_entry_at_the_next_start() {
    let test = Test::new();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    // Finished in the store, but its entry never made: as if the app closed right then.
    {
        let mut state = lock(&test.torrents.state);
        let entry = find(&mut state.entries, id).unwrap();
        entry.state = TorrentState::Finished;
        entry.finished_at = Some(1_700_000_000);
        test.torrents.store.update(entry).unwrap();
    }
    test.torrents.shut_down();
    assert!(test.history.last_download(SITE, UBUNTU).unwrap().is_none());
    let reopened = test.reopened();
    wait_until("it's in the history", || {
        test.history.last_download(SITE, UBUNTU).unwrap().is_some()
    });
    let past = test.history.last_download(SITE, UBUNTU).unwrap().unwrap();
    assert_eq!(past.downloaded_at, 1_700_000_000, "when it finished");
    wait_until("its finishing ends", || {
        lock(&reopened.state).finishing.is_empty()
    });
    // Once there, it isn't recorded again.
    let again = test.reopened();
    thread::sleep(Duration::from_millis(100));
    wait_until("nothing is finishing", || {
        lock(&again.state).finishing.is_empty()
    });
    assert_eq!(
        test.history
            .last_download(SITE, UBUNTU)
            .unwrap()
            .map(|past| past.id),
        Some(past.id)
    );
}

#[test]
fn a_finished_torrents_archives_are_unpacked_beside_them_and_kept() {
    let test = Test::new();
    let downloads = test.folder.path().join("downloads");
    test.settings
        .update(|settings| {
            settings.downloads.folder = Some(downloads.display().to_string());
            settings.downloads.unpack.after = crate::settings::AfterUnpacking::Delete;
        })
        .unwrap();
    let contents = TorrentContents {
        name: "Pack".to_owned(),
        files: vec![
            TorrentFile {
                path: "Pack/stuff.zip".to_owned(),
                size: 0,
            },
            TorrentFile {
                path: "Pack/notes.txt".to_owned(),
                size: 5,
            },
        ],
        ..holiday(Some(UBUNTU), None)
    };
    let id = test.ready_with(contents);
    test.torrents.start(id).unwrap();
    // What the engine wrote: a zip of one file, and a text.
    let pack = downloads.join("Torrent").join("Pack");
    std::fs::create_dir_all(&pack).unwrap();
    {
        let mut writer =
            zip::ZipWriter::new(std::fs::File::create(pack.join("stuff.zip")).unwrap());
        writer
            .start_file("readme.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut writer, b"inside").unwrap();
        writer.finish().unwrap();
    }
    std::fs::write(pack.join("notes.txt"), "notes").unwrap();
    test.engine
        .set(id, |status| status.phase = EnginePhase::Complete);
    test.torrents.tick(Instant::now());
    wait_until("its finishing ends", || {
        test.torrent(id).last_download.is_some() && lock(&test.torrents.state).finishing.is_empty()
    });
    assert_eq!(
        std::fs::read_to_string(pack.join("readme.txt")).unwrap(),
        "inside",
        "what it held, beside it"
    );
    assert!(
        pack.join("stuff.zip").exists(),
        "the archive kept for seeding, whatever Settings says"
    );
    assert!(!pack.join(".tsundoku-unpacking").exists());
    assert!(!pack.join(format!(".tsundoku-unpacking-{id}")).exists());
    let torrent = test.torrent(id);
    assert!(!torrent.unpacking);
    assert_eq!(torrent.unpack_problem, None);
}

impl Test {
    /// A torrent of two files (12 bytes), downloaded and complete at `at`: its ID, seeding or finished as Settings →
    /// Torrents says.
    fn complete(&self, hash: &str, at: Instant) -> i64 {
        let id = self.ready(hash);
        self.torrents.start(id).unwrap();
        self.engine.set(id, |status| {
            status.phase = EnginePhase::Complete;
            status.done = 12;
            status.wanted = 12;
        });
        self.torrents.tick(at);
        id
    }

    fn progress_of(&self, id: i64) -> TorrentProgress {
        self.torrent(id).progress.unwrap()
    }
}

#[test]
fn a_complete_torrent_is_recorded_at_once_and_seeds_until_its_ratio() {
    let test = Test::new();
    let started = Instant::now();
    let id = test.complete(UBUNTU, started);
    let seeding = test.torrent(id);
    assert_eq!(seeding.state, TorrentState::Seeding);
    assert!(seeding.finished_at.is_some());
    assert_eq!(
        lock(&test.engine.calls).as_slice(),
        [format!("resume data [{id}]")],
        "it stays in the engine, its resume data kept"
    );
    wait_until("it's in the history", || {
        test.history.last_download(SITE, UBUNTU).unwrap().is_some()
    });
    assert_eq!(
        seeding.progress.unwrap().seeding_target,
        Some(SeedingTarget::RatioOrTime {
            ratio_hundredths: 100,
            seconds_left: 24 * 60 * 60
        }),
        "the starting rule: a ratio of 1.0 or 24 hours"
    );
    assert_eq!(
        test.torrents.running_count(),
        0,
        "seeding isn't downloading"
    );

    // 11 bytes of its 12 uploaded: a ratio short of 1.0.
    test.engine.set(id, |status| {
        status.uploaded = 11;
        status.upload_speed = 3;
    });
    test.torrents.tick(started + Duration::from_secs(1));
    assert_eq!(test.state_of(id), TorrentState::Seeding);
    let progress = test.progress_of(id);
    assert_eq!((progress.uploaded, progress.upload_speed), (11, 3));
    assert_eq!(progress.seeded_seconds, 1);

    test.engine.set(id, |status| status.uploaded = 12);
    test.torrents.tick(started + Duration::from_secs(2));
    let finished = test.torrent(id);
    assert_eq!(finished.state, TorrentState::Finished);
    assert_eq!(finished.progress.unwrap().uploaded, 12);
    assert_eq!(
        lock(&test.engine.calls)[1..],
        [format!("resume data [{id}]"), format!("remove {id}")],
        "it leaves the engine once its resume data is kept"
    );
}

#[test]
fn seeding_stops_after_its_time_counted_only_while_it_seeds() {
    let test = Test::new();
    test.set_seeding(SeedUntil::RatioOrTime, 1000, 1);
    let started = Instant::now();
    let id = test.complete(UBUNTU, started);
    let at = |seconds: u64| started + Duration::from_secs(seconds);
    test.torrents.tick(at(10));
    assert_eq!(test.progress_of(id).seeded_seconds, 10);
    // Checking its files: not seeding meanwhile.
    test.engine.set(id, |status| {
        status.phase = EnginePhase::Checking { fraction: 0.5 };
    });
    test.torrents.tick(at(20));
    assert_eq!(test.state_of(id), TorrentState::Seeding);
    assert_eq!(test.progress_of(id).checked, Some(0.5));
    test.engine
        .set(id, |status| status.phase = EnginePhase::Complete);
    test.torrents.tick(at(30));
    test.torrents.tick(at(40));
    assert_eq!(test.progress_of(id).seeded_seconds, 20);
    // A long gap between two looks (the PC slept) counts 10 seconds at most.
    test.torrents.tick(at(100));
    assert_eq!(test.progress_of(id).seeded_seconds, 30);
    assert_eq!(
        test.progress_of(id).seeding_target,
        Some(SeedingTarget::RatioOrTime {
            ratio_hundredths: 1000,
            seconds_left: 30
        })
    );
    test.torrents.tick(at(110));
    test.torrents.tick(at(120));
    assert_eq!(test.state_of(id), TorrentState::Seeding);
    test.torrents.tick(at(130));
    assert_eq!(test.state_of(id), TorrentState::Finished, "a minute seeded");
    assert_eq!(test.progress_of(id).seeded_seconds, 60);
}

#[test]
fn whichever_comes_first_ends_it() {
    let test = Test::new();
    test.set_seeding(SeedUntil::RatioOrTime, 50, 60);
    let started = Instant::now();
    let id = test.complete(UBUNTU, started);
    test.engine.set(id, |status| status.uploaded = 6);
    test.torrents.tick(started + Duration::from_secs(1));
    assert_eq!(
        test.state_of(id),
        TorrentState::Finished,
        "a ratio of 0.5 long before the hour"
    );
}

#[test]
fn dont_seed_finishes_it_as_soon_as_its_files_are_complete() {
    let test = Test::new();
    test.dont_seed();
    let id = test.complete(UBUNTU, Instant::now());
    assert_eq!(test.state_of(id), TorrentState::Finished);
    assert_eq!(
        lock(&test.engine.calls).as_slice(),
        [format!("resume data [{id}]"), format!("remove {id}")]
    );
    wait_until("it's in the history", || {
        test.history.last_download(SITE, UBUNTU).unwrap().is_some()
    });
}

#[test]
fn seed_until_stopped_goes_on_until_stop_seeding_and_resume_seeding_seeds_again() {
    let test = Test::new();
    test.set_seeding(SeedUntil::Stopped, 100, 1);
    let started = Instant::now();
    let id = test.complete(UBUNTU, started);
    test.engine.set(id, |status| status.uploaded = 100);
    for second in 1..=20 {
        test.torrents
            .tick(started + Duration::from_secs(second * 10));
    }
    assert_eq!(test.state_of(id), TorrentState::Seeding);
    assert_eq!(
        test.progress_of(id).seeding_target,
        Some(SeedingTarget::UntilStopped)
    );

    test.torrents.stop_seeding(id).unwrap();
    let stopped = test.torrent(id);
    assert_eq!(stopped.state, TorrentState::Finished);
    assert_eq!(stopped.progress.unwrap().uploaded, 100);
    assert!(
        lock(&test.engine.calls).ends_with(&[
            format!("pause {id}"),
            format!("resume data [{id}]"),
            format!("remove {id}")
        ]),
        "{:?}",
        lock(&test.engine.calls)
    );
    assert!(matches!(
        test.torrents.stop_seeding(id),
        Err(DownloadError::WrongState)
    ));

    test.torrents.resume_seeding(id).unwrap();
    assert_eq!(test.state_of(id), TorrentState::Seeding);
    let job = lock(&test.engine.started).last().cloned().unwrap();
    assert!(job.upload_only, "a seed never downloads");
    assert_eq!(job.resume_data, Some(resume_of(id, 12)), "nothing checked");
}

#[test]
fn resume_seeding_once_its_target_is_behind_it_seeds_until_stopped() {
    let test = Test::new();
    let started = Instant::now();
    let id = test.complete(UBUNTU, started);
    test.engine.set(id, |status| status.uploaded = 30);
    test.torrents.tick(started + Duration::from_secs(1));
    assert_eq!(test.state_of(id), TorrentState::Finished, "a ratio of 2.5");

    test.torrents.resume_seeding(id).unwrap();
    let seeding = test.torrent(id);
    assert_eq!(seeding.state, TorrentState::Seeding);
    assert_eq!(
        seeding.progress.unwrap().seeding_target,
        Some(SeedingTarget::UntilStopped)
    );
    test.engine.set(id, |status| {
        status.phase = EnginePhase::Complete;
        status.done = 12;
        status.wanted = 12;
        status.uploaded = 50;
    });
    test.torrents.tick(started + Duration::from_secs(2));
    assert_eq!(
        test.state_of(id),
        TorrentState::Seeding,
        "until stopped by hand"
    );
    test.torrents.stop_seeding(id).unwrap();
    // Stopped by hand, it goes back to its rule the next time.
    let entry_past_target = lock(&test.torrents.state)
        .entries
        .iter()
        .find(|entry| entry.id == id)
        .unwrap()
        .seed_past_target;
    assert!(!entry_past_target);
}

#[test]
fn seeding_goes_on_across_a_restart_with_its_counts() {
    let test = Test::new();
    test.set_seeding(SeedUntil::RatioOrTime, 1000, 60);
    let started = Instant::now();
    let id = test.complete(UBUNTU, started);
    test.engine.set(id, |status| status.uploaded = 5);
    test.torrents.tick(started + Duration::from_secs(10));
    test.torrents.tick(started + Duration::from_secs(20));
    test.torrents.shut_down();
    assert!(
        lock(&test.engine.calls).contains(&format!("pause {id}")),
        "paused, so nothing changes before its resume data is kept"
    );

    let started_before = lock(&test.engine.started).len();
    let reopened = test.reopened();
    let seeding = reopened.list().into_iter().next().unwrap();
    assert_eq!(seeding.state, TorrentState::Seeding, "it seeds again");
    let job = lock(&test.engine.started).last().cloned().unwrap();
    assert_eq!(lock(&test.engine.started).len(), started_before + 1);
    assert!(job.upload_only);
    assert_eq!(job.resume_data, Some(resume_of(id, 12)));
    let kept = seeding.progress.unwrap();
    assert_eq!((kept.uploaded, kept.seeded_seconds), (5, 20));

    // The engine's counts start over; the kept ones go on.
    let later = Instant::now();
    test.engine.set(id, |status| {
        status.phase = EnginePhase::Complete;
        status.done = 12;
        status.wanted = 12;
        status.uploaded = 4;
    });
    reopened.tick(later);
    reopened.tick(later + Duration::from_secs(5));
    let progress = reopened
        .list()
        .into_iter()
        .next()
        .unwrap()
        .progress
        .unwrap();
    assert_eq!((progress.uploaded, progress.seeded_seconds), (9, 25));
}

#[test]
fn torrents_finished_before_seeding_came_stay_finished_and_resume_seeding_checks_them() {
    let test = Test::new();
    test.dont_seed();
    let id = test.complete(UBUNTU, Instant::now());
    // As a version without seeding left it: finished, with no resume data.
    test.torrents.shut_down();
    let resume_file = test
        .folder
        .path()
        .join("torrents")
        .join(format!("{UBUNTU}.resume"));
    std::fs::remove_file(&resume_file).unwrap();
    test.set_seeding(SeedUntil::RatioOrTime, 100, 24 * 60);
    let started_before = lock(&test.engine.started).len();
    let reopened = test.reopened();
    assert_eq!(
        reopened.list()[0].state,
        TorrentState::Finished,
        "nothing seeds by itself after the update"
    );
    assert_eq!(lock(&test.engine.started).len(), started_before);

    reopened.resume_seeding(id).unwrap();
    assert_eq!(reopened.list()[0].state, TorrentState::Seeding);
    let job = lock(&test.engine.started).last().cloned().unwrap();
    assert!(job.upload_only);
    assert_eq!(job.resume_data, None, "the engine checks its files first");
}

#[test]
fn seeds_dont_count_among_the_downloads_at_once_nor_for_the_close_question() {
    let test = Test::new();
    let started = Instant::now();
    let ids: Vec<i64> = (1..=4).map(|number| test.ready(&hash(number))).collect();
    for id in &ids {
        test.torrents.start(*id).unwrap();
    }
    assert_eq!(test.state_of(ids[3]), TorrentState::Waiting);
    test.engine.set(ids[0], |status| {
        status.phase = EnginePhase::Complete;
        status.done = 12;
        status.wanted = 12;
    });
    test.torrents.tick(started);
    assert_eq!(test.state_of(ids[0]), TorrentState::Seeding);
    assert_eq!(
        test.state_of(ids[3]),
        TorrentState::Downloading,
        "the next in line starts beside the seed"
    );
    assert_eq!(
        test.torrents.running_count(),
        3,
        "the seed isn't asked about"
    );
}

#[test]
fn a_seed_whose_files_went_leaves_torrents_for_history() {
    let test = Test::new();
    let started = Instant::now();
    let id = test.complete(UBUNTU, started);
    assert!(test.metadata_files().contains(&format!("{UBUNTU}.resume")));
    test.recorded(id);
    // Checked again (its files changed), and some of it lacks: done with, it leaves for History.
    test.engine.set(id, |status| {
        status.phase = EnginePhase::Downloading;
        status.done = 5;
        status.files_changed =
            Some("Holiday/notes.txt: The system cannot find the file specified.".to_owned());
    });
    test.torrents.tick(started + Duration::from_secs(1));
    assert!(!listed(&test, id));
    assert!(lock(&test.engine.removed).contains(&(id, false)));
    assert!(
        !test
            .metadata_files()
            .iter()
            .any(|file| file.starts_with(UBUNTU)),
        "nothing is kept of it but its History entry"
    );
    assert!(!test.history_paths().is_empty(), "History keeps it");

    // A file it can't read while it seeds: the same.
    let other = test.complete(&hash(4), started);
    test.engine.set(other, |status| {
        status.error = Some("file too short (Holiday/notes.txt)".to_owned());
    });
    test.torrents.tick(started + Duration::from_secs(2));
    assert!(!listed(&test, other));
}

#[test]
fn a_rule_changed_applies_to_torrents_seeding_now() {
    let test = Test::new();
    let started = Instant::now();
    let id = test.complete(UBUNTU, started);
    test.engine.set(id, |status| status.uploaded = 6);
    test.torrents.tick(started + Duration::from_secs(1));
    assert_eq!(test.state_of(id), TorrentState::Seeding, "a ratio of 0.5");
    test.set_seeding(SeedUntil::RatioOrTime, 50, 24 * 60);
    test.torrents.tick(started + Duration::from_secs(2));
    assert_eq!(test.state_of(id), TorrentState::Finished);

    let other = test.complete(&hash(2), started);
    assert_eq!(test.state_of(other), TorrentState::Seeding);
    test.dont_seed();
    test.torrents.tick(started + Duration::from_secs(3));
    assert_eq!(
        test.state_of(other),
        TorrentState::Finished,
        "Don't Seed stops a seed that had a target"
    );
    // Resumed under Don't Seed, its target is behind it: it seeds until stopped by hand.
    test.torrents.resume_seeding(other).unwrap();
    test.torrents.tick(started + Duration::from_secs(4));
    assert_eq!(test.state_of(other), TorrentState::Seeding);
}

#[test]
fn removing_a_seed_stops_it_and_undo_brings_it_back_finished() {
    let test = Test::new();
    let id = test.complete(UBUNTU, Instant::now());
    test.torrents.remove(&[id], false).unwrap();
    assert!(lock(&test.engine.removed).contains(&(id, false)));
    test.torrents.restore_removed().unwrap();
    assert_eq!(test.state_of(id), TorrentState::Finished);
}

#[test]
fn settings_are_kept_and_applied_at_once() {
    let test = Test::new();
    let options = test.torrents.options();
    let port = test
        .settings
        .get()
        .torrents
        .port
        .expect("picked to be shown");
    assert_eq!(
        options,
        TorrentOptions {
            seeding: SeedingSettings::default(),
            upload_limit: None,
            download_limit: None,
            downloads_at_once: 3,
            peers_per_torrent: None,
            port,
            port_forwarding: true,
            dht: true,
            local_discovery: true,
            require_encryption: false,
            proxy: None,
            folder: TorrentFolderSettings::default(),
            handlers: TorrentHandlers::default(),
            // On to start with, which these tests turn off but where they try it.
            unfinished: TorrentUnfinishedSettings {
                on: false,
                folder: None,
            },
            health: TorrentHealthSettings {
                slow_below: 50 * 1024,
                slow_for_seconds: 60,
            },
            after_seeding_archives: crate::settings::AfterUnpacking::Keep,
            default_unfinished_folder: test
                .settings
                .get()
                .downloads
                .resolved_folder()
                .join("Unfinished Torrents")
                .display()
                .to_string(),
            root: crate::settings::TorrentRoot::DownloadFolder,
            download_folder: test
                .settings
                .get()
                .downloads
                .resolved_folder()
                .display()
                .to_string(),
        },
        "a ratio of 1.0 or 24 hours, no limit, and the network's starting values, no folder, no handler, no torrent folder chosen"
    );
    let saved = test
        .torrents
        .save_options(TorrentOptions {
            seeding: SeedingSettings {
                until: SeedUntil::Stopped,
                ratio_hundredths: 0,
                minutes: 0,
            },
            upload_limit: Some(512 * 1024),
            ..options.clone()
        })
        .unwrap();
    assert_eq!(
        (saved.seeding.ratio_hundredths, saved.seeding.minutes),
        (1, 1),
        "a ratio and a time above nothing"
    );
    assert_eq!(
        test.configured().upload_limit,
        Some(512 * 1024),
        "the engine's limit changes at once"
    );
    let kept = test.settings.get().torrents;
    assert_eq!(kept.upload_limit, Some(512 * 1024));
    assert_eq!(kept.seeding.until, SeedUntil::Stopped);

    // The limit is the engine's from its start, the port kept beside it.
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    let configured = test.configured();
    assert_eq!(configured.upload_limit, Some(512 * 1024));
    assert_eq!(Some(configured.port), test.settings.get().torrents.port);

    test.torrents
        .save_options(TorrentOptions {
            upload_limit: Some(0),
            ..options
        })
        .unwrap();
    assert_eq!(test.configured().upload_limit, None, "0 is no limit");
}

#[test]
fn the_connection_settings_reach_the_engine_when_saved_and_at_its_start() {
    let test = Test::new();
    let options = test.torrents.options();
    let saved = test
        .torrents
        .save_options(TorrentOptions {
            port: 40_000,
            port_forwarding: false,
            dht: false,
            local_discovery: false,
            require_encryption: true,
            ..options
        })
        .unwrap();
    assert_eq!(saved.port, 40_000);
    let wanted = EngineSettings {
        port: 40_000,
        port_forwarding: false,
        dht: false,
        local_discovery: false,
        download_limit: None,
        upload_limit: None,
        peers_per_torrent: None,
        require_encryption: true,
        proxy: None,
    };
    assert_eq!(test.configured(), wanted, "at once");
    assert_eq!(test.settings.get().torrents.port, Some(40_000));

    // The next start runs with them from the first read.
    let reopened = test.reopened();
    lock(&test.engine.configured).clear();
    reopened.add_magnets(&[magnet(UBUNTU)]).unwrap();
    wait_until("it's read", || test.engine.reads_of(UBUNTU) == 1);
    assert_eq!(test.configured(), wanted);
    assert_eq!(reopened.options().port, 40_000, "kept");
}

#[test]
fn a_port_the_system_keeps_is_refused() {
    let test = Test::new();
    let options = test.torrents.options();
    let configured = lock(&test.engine.configured).len();
    let refused = test.torrents.save_options(TorrentOptions {
        port: 80,
        dht: false,
        ..options.clone()
    });
    assert!(
        matches!(
            refused,
            Err(DownloadError::InvalidTorrentSetting { ref setting }) if setting == "port"
        ),
        "{refused:?}"
    );
    assert_eq!(test.torrents.options(), options, "nothing changed");
    assert_eq!(lock(&test.engine.configured).len(), configured);
    assert!(
        test.torrents
            .save_options(TorrentOptions {
                port: 1024,
                ..options.clone()
            })
            .is_ok()
    );
    assert!(
        test.torrents
            .save_options(TorrentOptions {
                port: 65_535,
                ..options
            })
            .is_ok()
    );
}

#[test]
fn a_magnet_link_no_peer_answered_without_the_dht_says_so() {
    let test = Test::new();
    let options = test.torrents.options();
    test.torrents
        .save_options(TorrentOptions {
            dht: false,
            ..options
        })
        .unwrap();
    test.engine.answer(UBUNTU, Err(no_peers()));
    test.torrents.add_magnets(&[magnet(UBUNTU)]).unwrap();
    let failed = test.wait_for_state(test.only().id, TorrentState::NeedsAttention);
    assert_eq!(
        failed.problem,
        Some(TorrentError::NoPeers {
            seconds: 180,
            without_dht: true
        })
    );
}

#[test]
fn says_what_the_engine_knows_of_its_network() {
    let test = Test::new();
    assert_eq!(
        test.torrents.network_status(),
        NetworkStatus::NotRunning,
        "no session yet"
    );
    let port = test.torrents.options().port;
    *lock(&test.engine.network) = Some(EngineNetwork {
        listening: vec![port],
        failures: Vec::new(),
        forwarding: PortForwarding::Forwarded {
            port,
            by: PortMapper::Upnp,
        },
        connected_in_v4: false,
        connected_in_v6: true,
        proxy_error: None,
    });
    assert_eq!(
        test.torrents.network_status(),
        NetworkStatus::Running {
            listening: PortListening::Listening,
            forwarding: PortForwarding::Forwarded {
                port,
                by: PortMapper::Upnp
            },
            connected_in_v4: false,
            connected_in_v6: true,
        }
    );
}

#[test]
fn the_limits_reach_the_engine_when_saved_and_at_its_start() {
    let test = Test::new();
    let options = test.torrents.options();
    test.torrents
        .save_options(TorrentOptions {
            download_limit: Some(100 * 1024),
            peers_per_torrent: Some(50),
            ..options.clone()
        })
        .unwrap();
    let configured = test.configured();
    assert_eq!(
        (configured.download_limit, configured.peers_per_torrent),
        (Some(100 * 1024), Some(50)),
        "at once"
    );
    let kept = test.settings.get().torrents;
    assert_eq!(
        (kept.download_limit, kept.peers_per_torrent),
        (Some(100 * 1024), Some(50))
    );

    let reopened = test.reopened();
    lock(&test.engine.configured).clear();
    let id = test.ready(UBUNTU);
    reopened
        .start(id)
        .unwrap_or_else(|_| test.torrents.start(id).unwrap());
    let configured = test.configured();
    assert_eq!(
        (configured.download_limit, configured.peers_per_torrent),
        (Some(100 * 1024), Some(50)),
        "from its start"
    );

    test.torrents
        .save_options(TorrentOptions {
            download_limit: Some(0),
            peers_per_torrent: None,
            ..options
        })
        .unwrap();
    let configured = test.configured();
    assert_eq!(
        (configured.download_limit, configured.peers_per_torrent),
        (None, None),
        "0 is no limit, and none is the engine's own"
    );
}

#[test]
fn the_line_grows_and_shrinks_with_torrents_downloading_at_once() {
    let test = Test::new();
    test.dont_seed();
    let ids: Vec<i64> = (1..=5).map(|number| test.ready(&hash(number))).collect();
    let options = test.torrents.options();
    test.torrents
        .save_options(TorrentOptions {
            downloads_at_once: 1,
            ..options.clone()
        })
        .unwrap();
    for id in &ids {
        test.torrents.start(*id).unwrap();
    }
    assert_eq!(test.engine.started_ids(), ids[..1], "one at a time");

    // Raised, those waiting start at once.
    test.torrents
        .save_options(TorrentOptions {
            downloads_at_once: 4,
            ..options.clone()
        })
        .unwrap();
    assert_eq!(test.engine.started_ids(), ids[..4]);
    assert_eq!(test.state_of(ids[4]), TorrentState::Waiting);

    // Lowered, none running stops; the next waits until fewer run than it says.
    test.torrents
        .save_options(TorrentOptions {
            downloads_at_once: 2,
            ..options
        })
        .unwrap();
    assert_eq!(test.torrents.running_count(), 4, "nothing stops");
    for id in &ids[..2] {
        test.engine
            .set(*id, |status| status.phase = EnginePhase::Complete);
    }
    test.torrents.tick(Instant::now());
    assert_eq!(
        test.state_of(ids[4]),
        TorrentState::Waiting,
        "two still run, as many as it says"
    );
    test.engine
        .set(ids[2], |status| status.phase = EnginePhase::Complete);
    test.torrents.tick(Instant::now());
    assert_eq!(test.state_of(ids[4]), TorrentState::Downloading);
}

#[test]
fn unlimited_torrents_downloading_at_once_starts_all_waiting() {
    let test = Test::new();
    test.dont_seed();
    let ids: Vec<i64> = (1..=12).map(|number| test.ready(&hash(number))).collect();
    let options = test.torrents.options();
    test.torrents
        .save_options(TorrentOptions {
            downloads_at_once: crate::settings::NO_LIMIT,
            ..options
        })
        .unwrap();
    for id in &ids {
        test.torrents.start(*id).unwrap();
    }
    assert_eq!(test.engine.started_ids(), ids);
    assert_eq!(test.torrents.running_count(), 12);
}

#[test]
fn limits_out_of_their_range_are_refused() {
    let test = Test::new();
    let options = test.torrents.options();
    for (wrong, setting) in [
        (
            TorrentOptions {
                downloads_at_once: 11,
                ..options.clone()
            },
            "downloadsAtOnce",
        ),
        (
            TorrentOptions {
                peers_per_torrent: Some(1),
                ..options.clone()
            },
            "peersPerTorrent",
        ),
        (
            TorrentOptions {
                peers_per_torrent: Some(1001),
                ..options.clone()
            },
            "peersPerTorrent",
        ),
    ] {
        let refused = test.torrents.save_options(wrong.clone());
        assert!(
            matches!(
                refused,
                Err(DownloadError::InvalidTorrentSetting { setting: ref named }) if named == setting
            ),
            "{wrong:?}: {refused:?}"
        );
    }
    assert_eq!(test.torrents.options(), options, "nothing changed");
}

/// Settings → Torrents' proxy as the UI saves it.
fn proxy_options(user: &str, password: Option<&str>) -> Option<ProxyOptions> {
    Some(ProxyOptions {
        host: " proxy.example.org ".to_owned(),
        port: 1080,
        user: user.to_owned(),
        has_password: false,
        password: password.map(str::to_owned),
    })
}

#[test]
fn a_proxy_turns_the_dht_and_port_forwarding_off_and_back_on_when_cleared() {
    let test = Test::new();
    let options = test.torrents.options();
    test.torrents
        .save_options(TorrentOptions {
            proxy: proxy_options("", None),
            ..options.clone()
        })
        .unwrap();
    let configured = test.configured();
    assert_eq!(
        (
            configured.dht,
            configured.port_forwarding,
            configured.local_discovery
        ),
        (false, false, false),
        "nothing it can't take through the proxy, or that would go around it"
    );
    assert_eq!(
        configured.proxy,
        Some(EngineProxy {
            host: "proxy.example.org".to_owned(),
            port: 1080,
            user: String::new(),
            password: None,
        })
    );
    let kept = test.torrents.options();
    assert!(
        kept.dht && kept.port_forwarding && kept.local_discovery,
        "the switches stay as saved, for when it's cleared"
    );

    // From the engine's start too, and a read without peers says the DHT was off.
    test.engine.answer(UBUNTU, Err(no_peers()));
    test.torrents.add_magnets(&[magnet(UBUNTU)]).unwrap();
    let failed = test.wait_for_state(test.only().id, TorrentState::NeedsAttention);
    assert_eq!(
        failed.problem,
        Some(TorrentError::NoPeers {
            seconds: 180,
            without_dht: true
        })
    );

    test.torrents
        .save_options(TorrentOptions {
            proxy: None,
            ..kept
        })
        .unwrap();
    let configured = test.configured();
    assert_eq!(
        (
            configured.dht,
            configured.port_forwarding,
            configured.local_discovery,
            configured.proxy
        ),
        (true, true, true, None),
        "back on, cleared"
    );
}

#[test]
fn a_proxy_without_a_host_or_a_port_is_refused() {
    let test = Test::new();
    let options = test.torrents.options();
    for (host, port, setting) in [
        (" ", 1080, "proxyHost"),
        ("proxy example", 1080, "proxyHost"),
        ("proxy.example.org", 0, "proxyPort"),
    ] {
        let refused = test.torrents.save_options(TorrentOptions {
            proxy: Some(ProxyOptions {
                host: host.to_owned(),
                port,
                user: String::new(),
                has_password: false,
                password: None,
            }),
            ..options.clone()
        });
        assert!(
            matches!(
                refused,
                Err(DownloadError::InvalidTorrentSetting { setting: ref named }) if named == setting
            ),
            "{host} {port}: {refused:?}"
        );
    }
    assert_eq!(test.torrents.options(), options);
}

#[test]
fn says_the_proxy_takes_everything_and_what_went_wrong_with_it() {
    let test = Test::new();
    let options = test.torrents.options();
    test.torrents
        .save_options(TorrentOptions {
            proxy: proxy_options("", None),
            ..options
        })
        .unwrap();
    assert_eq!(test.torrents.network_status(), NetworkStatus::NotRunning);
    *lock(&test.engine.network) = Some(EngineNetwork {
        listening: Vec::new(),
        failures: Vec::new(),
        forwarding: PortForwarding::Off,
        connected_in_v4: false,
        connected_in_v6: false,
        proxy_error: Some("connect: refused".to_owned()),
    });
    assert_eq!(
        test.torrents.network_status(),
        NetworkStatus::Proxied {
            connected: false,
            error: Some("connect: refused".to_owned())
        }
    );
}

#[test]
fn the_proxys_password_is_never_in_settings_json_nor_in_the_debug_log() {
    let test = Test::new();
    let options = test.torrents.options();
    let saved = test.torrents.save_options(TorrentOptions {
        proxy: proxy_options("someone", Some("pa55word")),
        ..options.clone()
    });
    if cfg!(not(windows)) {
        // Only Windows keeps it, encrypted for its account.
        assert!(saved.is_err());
        return;
    }
    let saved = saved.unwrap();
    let proxy = saved.proxy.clone().unwrap();
    assert!(proxy.has_password && proxy.password.is_none(), "{proxy:?}");
    let file = std::fs::read_to_string(test.folder.path().join("settings.json")).unwrap();
    assert!(!file.contains("pa55word"), "{file}");
    assert!(file.contains("someone"), "the user name is kept there");
    assert_eq!(
        test.configured().proxy.unwrap().password,
        Password::new("pa55word")
    );
    let line = downloading::SettingsLine {
        settings: &test.settings.get().torrents,
        port: saved.port,
        has_password: true,
    }
    .to_string();
    assert!(
        !line.contains("pa55word") && !line.contains("someone"),
        "{line}"
    );
    assert!(
        line.ends_with(
            "proxy proxy.example.org:1080, with a user name and a password, files from a folder off, unfinished \
             torrents straight into their folders, torrent folder the download folder"
        ),
        "{line}"
    );

    // Kept across a restart, and kept when saved again without one typed.
    let reopened = test.reopened();
    assert!(reopened.options().proxy.unwrap().has_password);
    reopened
        .save_options(TorrentOptions {
            proxy: proxy_options("someone", None),
            ..options.clone()
        })
        .unwrap();
    assert!(reopened.options().proxy.unwrap().has_password);

    // Forgotten when emptied, or with the user name or the proxy.
    reopened
        .save_options(TorrentOptions {
            proxy: proxy_options("someone", Some("")),
            ..options.clone()
        })
        .unwrap();
    assert!(!reopened.options().proxy.unwrap().has_password);
    reopened
        .save_options(TorrentOptions {
            proxy: proxy_options("someone", Some("again")),
            ..options.clone()
        })
        .unwrap();
    reopened
        .save_options(TorrentOptions {
            proxy: None,
            ..options
        })
        .unwrap();
    assert!(
        !test
            .folder
            .path()
            .join("accounts")
            .join("torrent-proxy.json")
            .exists()
    );
}

/// The folder .torrent files are taken from, in the test's own folder, and what reading one there gives.
impl Test {
    /// Turns the folder on (or off), as `folder` with the Recycle Bin as said, without a look.
    fn take_from_folder(&self, on: bool, recycle: bool) -> PathBuf {
        let folder = self.folder.path().join("Saved");
        std::fs::create_dir_all(&folder).unwrap();
        let shown = folder.display().to_string();
        self.settings
            .update(|settings| {
                settings.torrents.folder = TorrentFolderSettings {
                    on,
                    folder: Some(shown),
                    recycle,
                }
            })
            .unwrap();
        folder
    }

    /// Saves a .torrent file of the holiday torrent with this v1 hash in the folder, under `name`.
    fn save_in(&self, folder: &Path, name: &str, hash: &str) -> Vec<u8> {
        let bytes = self.engine.torrent_file(holiday(Some(hash), None));
        std::fs::write(folder.join(name), &bytes).unwrap();
        bytes
    }

    fn hashes(&self) -> Vec<String> {
        self.torrents
            .list()
            .into_iter()
            .filter_map(|torrent| torrent.info_hash)
            .collect()
    }

    /// The names the folder's kept file remembers.
    fn remembered(&self) -> Vec<String> {
        let kept: serde_json::Value = serde_json::from_slice(
            &std::fs::read(self.folder.path().join("torrents").join("folder.json")).unwrap(),
        )
        .unwrap();
        let mut names: Vec<String> = kept["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|file| file["name"].as_str().unwrap().to_owned())
            .collect();
        names.sort();
        names
    }
}

#[test]
fn files_in_the_folder_when_its_turned_on_are_left_alone_and_those_saved_after_taken() {
    let test = Test::new();
    let folder = test.take_from_folder(false, false);
    test.save_in(&folder, "old.torrent", &hash(1));
    test.torrents.look_in_folder(Instant::now());
    assert_eq!(test.torrents.folder_status().state, TorrentFolderState::Off);

    // Turned on through Settings: what's there is remembered at once.
    let options = test.torrents.options();
    test.torrents
        .save_options(TorrentOptions {
            folder: TorrentFolderSettings {
                on: true,
                ..options.folder.clone()
            },
            ..options
        })
        .unwrap();
    assert_eq!(test.remembered(), ["old.torrent"]);
    let status = test.torrents.folder_status();
    assert_eq!(status.state, TorrentFolderState::Looking);
    assert_eq!(status.folder, Some(folder.display().to_string()));
    test.torrents.look_in_folder(Instant::now());
    assert!(
        test.torrents.list().is_empty(),
        "the old file is left alone"
    );

    test.save_in(&folder, "new.torrent", &hash(2));
    std::fs::write(folder.join("notes.txt"), "not a torrent's name").unwrap();
    std::fs::create_dir(folder.join("sub")).unwrap();
    test.save_in(&folder.join("sub"), "deeper.torrent", &hash(3));
    test.torrents.look_in_folder(Instant::now());
    assert_eq!(test.hashes(), [hash(2)], "subfolders aren't looked in");
    let taken = test.only();
    assert_eq!(taken.state, TorrentState::Ready);
    assert!(!taken.copied);
    assert_eq!(lock(&test.listener.announced).as_slice(), ["Holiday"]);
    assert!(folder.join("new.torrent").exists(), "it stays where it is");
    assert_eq!(test.remembered(), ["new.torrent", "old.torrent"]);

    test.torrents.look_in_folder(Instant::now());
    assert_eq!(test.torrents.list().len(), 1, "nothing is taken twice");
}

#[test]
fn a_temporary_name_is_read_once_renamed_and_a_file_half_written_once_whole() {
    let test = Test::new();
    let folder = test.take_from_folder(true, false);
    let now = Instant::now();
    test.torrents.look_in_folder(now);

    // Firefox: an empty placeholder under the final name, the download under ".part", renamed over it at the end.
    let bytes = test.save_in(&folder, "Holiday.torrent.part", &hash(1));
    std::fs::write(folder.join("Holiday.torrent"), b"").unwrap();
    test.torrents.look_in_folder(now);
    assert!(test.torrents.list().is_empty());
    std::fs::rename(
        folder.join("Holiday.torrent.part"),
        folder.join("Holiday.torrent"),
    )
    .unwrap();
    test.torrents.look_in_folder(now + Duration::from_secs(1));
    assert_eq!(test.hashes(), [hash(1)]);

    // A copy under way: read again at each look until it's whole.
    let whole = test.engine.torrent_file(holiday(Some(&hash(2)), None));
    std::fs::write(folder.join("Copied.torrent"), &whole[..whole.len() / 2]).unwrap();
    test.torrents.look_in_folder(now + Duration::from_secs(2));
    test.torrents.look_in_folder(now + Duration::from_secs(4));
    assert_eq!(test.torrents.list().len(), 1);
    std::fs::write(folder.join("Copied.torrent"), &whole).unwrap();
    test.torrents.look_in_folder(now + Duration::from_secs(6));
    assert_eq!(test.hashes(), [hash(1), hash(2)]);
    drop(bytes);
}

#[test]
fn a_file_that_isnt_a_torrent_is_left_alone_once_it_stops_changing() {
    let test = Test::new();
    let folder = test.take_from_folder(true, false);
    let now = Instant::now();
    test.torrents.look_in_folder(now);
    std::fs::write(folder.join("page.torrent"), b"<html>Sign in</html>").unwrap();
    test.torrents.look_in_folder(now);
    test.torrents
        .look_in_folder(now + SETTLE - Duration::from_millis(1));
    assert_eq!(test.remembered(), Vec::<String>::new(), "given time");
    test.torrents.look_in_folder(now + SETTLE);
    assert_eq!(test.remembered(), ["page.torrent"], "left alone");

    // Never read again while it's there unchanged, whatever it would read as now.
    lock(&test.engine.files).insert(
        b"<html>Sign in</html>".to_vec(),
        holiday(Some(&hash(1)), None),
    );
    test.torrents.look_in_folder(now + SETTLE * 2);
    assert!(
        test.torrents.list().is_empty(),
        "says nothing, adds nothing"
    );
}

#[test]
fn a_file_taken_isnt_taken_again_and_one_saved_while_closed_is_taken_at_the_next_start() {
    let test = Test::new();
    let folder = test.take_from_folder(true, false);
    test.torrents.look_in_folder(Instant::now());
    test.save_in(&folder, "first.torrent", &hash(1));
    test.torrents.look_in_folder(Instant::now());
    let first = test.only().id;
    test.torrents.remove(&[first], false).unwrap();

    // The next start: the file left in place isn't added again, one saved meanwhile is.
    test.save_in(&folder, "while closed.torrent", &hash(2));
    let next = test.reopened();
    next.look_in_folder(Instant::now());
    let hashes: Vec<String> = next
        .list()
        .into_iter()
        .filter_map(|torrent| torrent.info_hash)
        .collect();
    assert_eq!(hashes, [hash(2)]);

    // Rewritten under the same name, it's another file.
    test.save_in(&folder, "first.torrent", &hash(3));
    next.look_in_folder(Instant::now());
    assert_eq!(next.list().len(), 2);
}

#[test]
fn turned_off_and_on_again_what_was_saved_meanwhile_is_left_alone() {
    let test = Test::new();
    let folder = test.take_from_folder(true, false);
    test.torrents.look_in_folder(Instant::now());
    test.take_from_folder(false, false);
    test.torrents.look_in_folder(Instant::now());
    test.save_in(&folder, "while off.torrent", &hash(1));
    test.torrents.look_in_folder(Instant::now());
    test.take_from_folder(true, false);
    test.torrents.look_in_folder(Instant::now());
    test.torrents.look_in_folder(Instant::now());
    assert!(test.torrents.list().is_empty());
    assert_eq!(test.remembered(), ["while off.torrent"]);
}

#[test]
fn one_here_already_or_downloaded_before_is_left_alone_where_it_is() {
    let test = Test::new();
    let (id, _) = finished_course(&test);
    wait_until("it's in the history", || {
        test.torrent(id).last_download.is_some()
    });
    wait_until("its finishing ends", || {
        lock(&test.torrents.state).finishing.is_empty()
    });
    test.torrents.remove(&[id], false).unwrap();
    test.ready_with(holiday(Some(&hash(1)), None));

    let folder = test.take_from_folder(true, true);
    test.torrents.look_in_folder(Instant::now());
    test.save_in(&folder, "downloaded before.torrent", UBUNTU);
    test.save_in(&folder, "here already.torrent", &hash(1));
    test.torrents.look_in_folder(Instant::now());
    assert_eq!(test.hashes(), [hash(1)]);
    assert!(
        lock(&test.recycle_bin.recycled).is_empty(),
        "only one added goes"
    );
    assert_eq!(
        test.remembered(),
        ["downloaded before.torrent", "here already.torrent"]
    );
}

#[test]
fn the_recycle_bin_switch_sends_each_file_there_once_added() {
    let test = Test::new();
    let folder = test.take_from_folder(true, true);
    let now = Instant::now();
    test.torrents.look_in_folder(now);
    test.save_in(&folder, "Holiday.torrent", &hash(1));
    test.torrents.look_in_folder(now);
    assert_eq!(test.hashes(), [hash(1)]);
    assert!(
        lock(&test.recycle_bin.recycled).is_empty(),
        "newly added file stays on disk during the settle period"
    );
    assert!(folder.join("Holiday.torrent").exists());

    test.torrents
        .look_in_folder(now + RECYCLE_SETTLE - Duration::from_millis(1));
    assert!(
        lock(&test.recycle_bin.recycled).is_empty(),
        "still waiting before RECYCLE_SETTLE elapses"
    );

    test.torrents.look_in_folder(now + RECYCLE_SETTLE);
    assert_eq!(
        lock(&test.recycle_bin.recycled).as_slice(),
        [folder.join("Holiday.torrent")]
    );
    assert_eq!(
        test.remembered(),
        Vec::<String>::new(),
        "a recycled file is forgotten"
    );
}

#[test]
fn pending_recycle_is_cancelled_when_file_changes_or_recycle_is_turned_off() {
    let test = Test::new();
    let folder = test.take_from_folder(true, true);
    let now = Instant::now();
    test.torrents.look_in_folder(now);

    // Turning Recycle Bin off before RECYCLE_SETTLE cancels the pending recycle.
    test.save_in(&folder, "Keep.torrent", &hash(1));
    test.torrents.look_in_folder(now);
    assert_eq!(test.hashes(), [hash(1)]);
    test.take_from_folder(true, false);
    test.torrents.look_in_folder(now + RECYCLE_SETTLE);
    assert!(lock(&test.recycle_bin.recycled).is_empty());
    assert!(folder.join("Keep.torrent").exists());

    // Rewriting a file under the same name before RECYCLE_SETTLE cancels recycling the original entry.
    test.take_from_folder(true, true);
    test.save_in(&folder, "Swap.torrent", &hash(2));
    test.torrents.look_in_folder(now + RECYCLE_SETTLE * 2);
    assert_eq!(test.hashes(), [hash(1), hash(2)]);
    let replacement = test.engine.torrent_file(holiday(Some(&hash(3)), None));
    std::fs::write(folder.join("Swap.torrent"), &replacement).unwrap();
    // Advance past the first settle, which cancels recycling the old file and adds the new one.
    test.torrents.look_in_folder(now + RECYCLE_SETTLE * 3);
    assert!(lock(&test.recycle_bin.recycled).is_empty());
    assert_eq!(test.hashes(), [hash(1), hash(2), hash(3)]);
    // After the new file's own settle elapses, it moves to the Recycle Bin.
    test.torrents.look_in_folder(now + RECYCLE_SETTLE * 4);
    assert_eq!(
        lock(&test.recycle_bin.recycled).as_slice(),
        [folder.join("Swap.torrent")]
    );
}

#[test]
fn a_folder_gone_says_so_and_what_arrives_once_its_back_is_taken() {
    let test = Test::new();
    let folder = test.take_from_folder(true, false);
    test.save_in(&folder, "before.torrent", &hash(1));
    test.torrents.look_in_folder(Instant::now());

    let away = test.folder.path().join("Unplugged");
    std::fs::rename(&folder, &away).unwrap();
    test.torrents.look_in_folder(Instant::now());
    assert_eq!(
        test.torrents.folder_status().state,
        TorrentFolderState::Missing
    );
    test.save_in(&away, "meanwhile.torrent", &hash(2));
    std::fs::rename(&away, &folder).unwrap();
    test.torrents.look_in_folder(Instant::now());
    assert_eq!(
        test.torrents.folder_status().state,
        TorrentFolderState::Looking
    );
    assert_eq!(
        test.hashes(),
        [hash(2)],
        "what it had before stays left alone"
    );
}

#[test]
fn download_right_away_starts_one_taken_from_the_folder() {
    let test = Test::new();
    test.settings
        .update(|settings| settings.adding.download_right_away = true)
        .unwrap();
    let folder = test.take_from_folder(true, false);
    test.torrents.look_in_folder(Instant::now());
    test.save_in(&folder, "Holiday.torrent", &hash(1));
    test.torrents.look_in_folder(Instant::now());
    let id = test.only().id;
    test.wait_for_state(id, TorrentState::Downloading);
}

#[test]
fn a_folder_that_isnt_a_full_path_is_refused() {
    let test = Test::new();
    let options = test.torrents.options();
    let refused = test.torrents.save_options(TorrentOptions {
        folder: TorrentFolderSettings {
            on: true,
            folder: Some("Downloads".to_owned()),
            recycle: false,
        },
        ..options
    });
    assert!(matches!(
        refused,
        Err(DownloadError::InvalidTorrentSetting { setting }) if setting == "folder"
    ));
    assert!(!test.settings.get().torrents.folder.on);
}

/// The exe the tests' torrents run as, which the handlers register.
const TEST_EXE: &str = r"C:\Tsundoku\Tsundoku.exe";

#[test]
fn the_ticks_register_this_copy_and_settings_say_who_opens_them() {
    let test = Test::new();
    let tick = |handlers| {
        test.torrents
            .save_options(TorrentOptions {
                handlers,
                ..test.torrents.options()
            })
            .unwrap();
        test.torrents.handlers_status()
    };
    let both = tick(TorrentHandlers {
        magnet: true,
        torrent_files: true,
    });
    assert!(both.owned_by_this_copy);
    assert_eq!(both.effective_ids, ["magnet", ".torrent"]);
    assert_eq!(
        test.registry
            .get(r"Software\Classes\Tsundoku.Magnet\shell\open\command", ""),
        Some(format!("\"{TEST_EXE}\" \"%1\""))
    );
    assert!(!tick(TorrentHandlers::default()).registered);
}

#[test]
fn what_windows_opens_with_tsundoku_is_added_as_pasted_and_junk_is_left_alone() {
    let test = Test::new();
    let added = test
        .torrents
        .add_opened(&Opened::Magnet(magnet(UBUNTU)))
        .unwrap();
    assert_eq!(added.added, 1);
    let read = test.wait_for_state(test.only().id, TorrentState::Ready);
    assert!(!read.copied);
    // It's announced once it's Ready, just after.
    wait_until("the opened magnet link is announced", || {
        lock(&test.listener.announced).as_slice() == ["Holiday"]
    });
    assert_eq!(
        test.torrents
            .add_opened(&Opened::Magnet(magnet(UBUNTU)))
            .unwrap()
            .already_here,
        1
    );

    let folder = test.folder.path().join("Opened");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("Holiday.torrent");
    std::fs::write(
        &file,
        test.engine.torrent_file(holiday(Some(&hash(1)), None)),
    )
    .unwrap();
    assert_eq!(
        test.torrents
            .add_opened(&Opened::File(file.clone()))
            .unwrap()
            .added,
        1
    );
    wait_until("the opened .torrent file is announced too", || {
        lock(&test.listener.announced).as_slice() == ["Holiday", "Holiday"]
    });
    assert!(file.exists(), "the file opened stays where it is");

    let page = folder.join("page.torrent");
    std::fs::write(&page, b"<html>Not a torrent</html>").unwrap();
    assert_eq!(test.torrents.add_opened(&Opened::File(page)), None);
    assert_eq!(
        test.torrents.list().len(),
        2,
        "nothing for a file that isn't one"
    );
}

#[test]
fn recently_adopted_browser_torrent_silently_deduplicates_os_open_until_window_expires() {
    let test = Test::new();
    let folder = test.folder.path().join("AdoptRace");
    std::fs::create_dir_all(&folder).unwrap();
    let adopted_file = folder.join("Race.torrent");
    let copy_file = folder.join("RaceCopy.torrent");
    let bytes = test.engine.torrent_file(holiday(Some(&hash(1)), None));
    std::fs::write(&adopted_file, &bytes).unwrap();
    std::fs::write(&copy_file, &bytes).unwrap();

    let now = Instant::now();
    let adopted = test
        .torrents
        .add_adopted_browser_file_at("Race.torrent", &bytes, &adopted_file, false, now)
        .unwrap();
    assert_eq!(adopted.added.added, 1);
    assert!(!adopted.suppress_already_here);

    // Same path inside RECENT_ADOPT_WINDOW -> silently ignored.
    assert_eq!(
        test.torrents.add_opened_at(
            &Opened::File(adopted_file.clone()),
            now + Duration::from_secs(1)
        ),
        None
    );
    // Different path with the same info hash inside RECENT_ADOPT_WINDOW -> silently ignored.
    assert_eq!(
        test.torrents.add_opened_at(
            &Opened::File(copy_file.clone()),
            now + Duration::from_secs(2)
        ),
        None
    );

    // Adopting an already-present torrent still records it in the recent-adopt window.
    let re_adopted = test
        .torrents
        .add_adopted_browser_file_at(
            "Race.torrent",
            &bytes,
            &adopted_file,
            false,
            now + Duration::from_secs(5),
        )
        .unwrap();
    assert_eq!(re_adopted.added.already_here, 1);
    assert!(!re_adopted.suppress_already_here);
    assert_eq!(
        test.torrents.add_opened_at(
            &Opened::File(adopted_file.clone()),
            now + Duration::from_secs(12),
        ),
        None,
        "re-adopt refreshed the dedupe window"
    );

    // Once RECENT_ADOPT_WINDOW expires, a genuine OS open reports already_here == 1.
    assert_eq!(
        test.torrents
            .add_opened_at(
                &Opened::File(adopted_file),
                now + Duration::from_secs(5) + RECENT_ADOPT_WINDOW,
            )
            .unwrap()
            .already_here,
        1
    );
}

#[test]
fn os_open_beating_browser_adopt_suppresses_duplicate_adopt_notice_for_same_file_only() {
    let test = Test::new();
    let folder = test.folder.path().join("ReverseRace");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("Fast.torrent");
    let other_file = folder.join("OtherFast.torrent");
    let bytes = test.engine.torrent_file(holiday(Some(&hash(4)), None));
    std::fs::write(&file, &bytes).unwrap();
    std::fs::write(&other_file, &bytes).unwrap();

    let now = Instant::now();
    assert_eq!(
        test.torrents
            .add_opened_at(&Opened::File(file.clone()), now)
            .unwrap()
            .added,
        1
    );

    // Same file adopted within RECENT_ADOPT_WINDOW suppresses the duplicate notice.
    let same_path = test
        .torrents
        .add_adopted_browser_file_at(
            "Fast.torrent",
            &bytes,
            &file,
            false,
            now + Duration::from_secs(1),
        )
        .unwrap();
    assert_eq!(same_path.added.already_here, 1);
    assert!(same_path.suppress_already_here);

    // Different file path is NOT suppressed as the same reverse race.
    let diff_path = test
        .torrents
        .add_adopted_browser_file_at(
            "OtherFast.torrent",
            &bytes,
            &other_file,
            false,
            now + Duration::from_secs(1),
        )
        .unwrap();
    assert_eq!(diff_path.added.already_here, 1);
    assert!(!diff_path.suppress_already_here);

    // Same file after RECENT_ADOPT_WINDOW expires is NOT suppressed.
    let expired = test
        .torrents
        .add_adopted_browser_file_at(
            "Fast.torrent",
            &bytes,
            &file,
            false,
            now + RECENT_ADOPT_WINDOW,
        )
        .unwrap();
    assert_eq!(expired.added.already_here, 1);
    assert!(!expired.suppress_already_here);
}

#[test]
fn download_right_away_starts_what_windows_opened_with_tsundoku() {
    let test = Test::new();
    test.settings
        .update(|settings| settings.adding.download_right_away = true)
        .unwrap();
    test.torrents
        .add_opened(&Opened::Magnet(magnet(&hash(1))))
        .unwrap();
    let id = test.only().id;
    test.wait_for_state(id, TorrentState::Downloading);
}

#[test]
fn browser_torrent_and_magnet_go_straight_to_torrents_and_wait_if_in_history() {
    let test = Test::new();
    test.settings
        .update(|settings| settings.adding.download_right_away = true)
        .unwrap();

    // Valid .torrent bytes start automatically when Download Right Away is on and never enter History for the file.
    let bytes = test.engine.torrent_file(holiday(Some(&hash(1)), None));
    assert!(test.torrents.is_valid_torrent_file(&bytes));
    assert!(!test.torrents.is_valid_torrent_file(b"not-a-torrent"));
    assert_eq!(
        test.torrents
            .add_browser_file("Holiday.torrent", &bytes, false)
            .unwrap()
            .added,
        1
    );
    let id = test.only().id;
    test.wait_for_state(id, TorrentState::Downloading);

    // Invalid .torrent bytes are rejected without inserting a NeedsAttention placeholder.
    assert!(
        test.torrents
            .add_browser_file("bad.torrent", b"<html>bad</html>", false)
            .is_err()
    );
    assert_eq!(test.torrents.list().len(), 1);

    // Same info hash already downloaded in History stays Ready without auto-starting.
    test.torrents.remove(&[id], false).unwrap();
    let completed = test.complete(UBUNTU, Instant::now());
    wait_until("recorded in history", || {
        test.history.last_download(SITE, UBUNTU).unwrap().is_some()
    });
    test.torrents.remove(&[completed], false).unwrap();
    let ubuntu_bytes = test.engine.torrent_file(holiday(Some(UBUNTU), None));
    let again = test
        .torrents
        .add_browser_file("Ubuntu.torrent", &ubuntu_bytes, false)
        .unwrap();
    assert_eq!(again.added, 1);
    let second = test.only();
    assert_eq!(second.state, TorrentState::Ready);

    // Shift+Alt+click (`skip_duplicate = true`) bypasses Downloaded Before and auto-starts when Download Right Away applies.
    test.torrents.remove(&[second.id], false).unwrap();
    let forced = test
        .torrents
        .add_browser_file("Ubuntu.torrent", &ubuntu_bytes, true)
        .unwrap();
    assert_eq!(forced.added, 1);
    let third = test.only();
    test.wait_for_state(third.id, TorrentState::Downloading);

    // Browser magnet link uses Origin::Browser and is read immediately.
    let announced_before_mag = lock(&test.listener.announced).len();
    let mag = test
        .torrents
        .add_browser_magnet(&magnet(&hash(2)), false)
        .unwrap();
    assert_eq!(mag.added, 1);
    let mag_id = test
        .torrents
        .list()
        .into_iter()
        .find(|entry| entry.info_hash.as_deref() == Some(&hash(2)))
        .expect("browser magnet")
        .id;
    test.wait_for_state(mag_id, TorrentState::Downloading);
    wait_until("browser magnet announced", || {
        lock(&test.listener.announced).len() > announced_before_mag
    });

    // Browser-sent magnet batch uses Origin::Browser and announces once metadata is read.
    test.settings
        .update(|settings| settings.adding.download_right_away = false)
        .unwrap();
    let announced_before = lock(&test.listener.announced).len();
    let sent = test
        .torrents
        .add_browser_magnets(&[magnet(&hash(3))])
        .unwrap();
    assert_eq!(sent.added, 1);
    let sent_id = test
        .torrents
        .list()
        .into_iter()
        .find(|entry| entry.info_hash.as_deref() == Some(&hash(3)))
        .expect("sent browser magnet")
        .id;
    test.wait_for_state(sent_id, TorrentState::Ready);
    wait_until("sent browser magnet announced", || {
        lock(&test.listener.announced).len() > announced_before
    });
}

impl Test {
    /// Unfinished torrents downloaded apart, as Settings → Torrents has them to start with, in a download folder of the
    /// test's own: its "Torrent" folder is where they go, its "Unfinished Torrents" where they download.
    fn download_apart(&self) -> (PathBuf, PathBuf) {
        let downloads = self.folder.path().join("downloads");
        self.settings
            .update(|settings| {
                settings.downloads.folder = Some(downloads.display().to_string());
                settings.torrents.unfinished.on = true;
            })
            .unwrap();
        (
            downloads.join("Unfinished Torrents"),
            downloads.join("Torrent"),
        )
    }

    /// The holiday torrent's two files, written where it downloads.
    fn write_holiday(&self, folder: &Path) {
        let photos = folder.join("Holiday").join("photos");
        std::fs::create_dir_all(&photos).unwrap();
        std::fs::write(folder.join("Holiday").join("notes.txt"), b"notes").unwrap();
        std::fs::write(photos.join("beach.jpg"), b"beach!!").unwrap();
    }

    /// The engine says a download is complete, and the list looks.
    fn complete_holiday(&self, id: i64, at: Instant) {
        self.engine.set(id, |status| {
            status.phase = EnginePhase::Complete;
            status.done = 12;
            status.downloaded = 12;
        });
        self.torrents.tick(at);
    }
}

#[test]
fn a_torrent_downloads_apart_then_moves_into_its_folder_and_seeds_from_there() {
    let test = Test::new();
    let (apart, folder) = test.download_apart();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    let started = test.torrent(id);
    assert_eq!(started.download_folder, Some(apart.display().to_string()));
    assert_eq!(started.move_to, Some(folder.display().to_string()));
    assert_eq!(
        lock(&test.engine.started)[0].folder,
        apart,
        "the engine writes apart"
    );
    assert!(apart.is_dir(), "made at Start");

    test.write_holiday(&apart);
    test.complete_holiday(id, Instant::now());
    let calls = lock(&test.engine.calls).clone();
    let kept = calls
        .iter()
        .position(|call| call == &format!("resume data [{id}]"))
        .expect("its resume data kept");
    let removed = calls
        .iter()
        .position(|call| call == &format!("remove {id}"))
        .expect("out of the engine");
    assert!(kept < removed, "{calls:?}");

    let seeding = test.wait_for_state(id, TorrentState::Seeding);
    assert_eq!(seeding.download_folder, Some(folder.display().to_string()));
    assert_eq!((seeding.move_to, seeding.moved), (None, None));
    assert_eq!(
        std::fs::read(folder.join("Holiday").join("photos").join("beach.jpg")).unwrap(),
        b"beach!!"
    );
    assert!(!apart.exists(), "Unfinished Torrents goes once empty");
    let seed = lock(&test.engine.started).last().cloned().unwrap();
    assert_eq!(seed.folder, folder, "it seeds from its folder");
    assert!(seed.upload_only);
    assert_eq!(
        seed.resume_data,
        Some(resume_of(id, 12)),
        "from what was kept as it completed, so nothing is checked again"
    );
    wait_until("it's in the history", || {
        test.torrent(id).last_download.is_some_and(|past| {
            past.file_path.starts_with(&folder.display().to_string()) && past.file_exists
        })
    });
    assert_eq!(
        test.reopened().list()[0].download_folder,
        Some(folder.display().to_string())
    );
}

#[test]
fn a_rule_saying_not_to_seed_finishes_a_torrent_once_its_files_are_moved() {
    let test = Test::new();
    let (apart, _) = test.download_apart();
    let watched = test.folder.path().join("watched");
    let rule = FolderRule {
        folder: watched.display().to_string(),
        seed: Some(false),
        ..the_folder_rule()
    };
    test.settings
        .update(|settings| settings.rules.list.push(rule))
        .unwrap();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    assert_eq!(
        test.torrent(id).move_to,
        Some(watched.display().to_string())
    );
    test.write_holiday(&apart);
    std::fs::write(apart.join(format!(".{UBUNTU}.parts")), b"parts").unwrap();
    test.complete_holiday(id, Instant::now());
    let finished = test.wait_for_state(id, TorrentState::Finished);
    assert_eq!(
        finished.download_folder,
        Some(watched.display().to_string())
    );
    assert!(watched.join("Holiday").join("notes.txt").exists());
    assert!(
        !watched.join(format!(".{UBUNTU}.parts")).exists(),
        "nothing but its files in a folder another app empties"
    );
    assert_eq!(lock(&test.engine.started).len(), 1, "never seeded");

    // Straight into its folder, the same rule finishes it as soon as it's complete.
    test.settings
        .update(|settings| settings.torrents.unfinished.on = false)
        .unwrap();
    let other = test.ready(&hash(2));
    test.torrents.start(other).unwrap();
    assert_eq!(test.torrent(other).move_to, None);
    test.complete_holiday(other, Instant::now());
    assert_eq!(test.state_of(other), TorrentState::Finished);
}

#[test]
fn files_that_cant_move_need_attention_and_try_again_moves_them() {
    let test = Test::new();
    let (apart, folder) = test.download_apart();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    test.dont_seed();
    // Only one of its files is there.
    std::fs::create_dir_all(apart.join("Holiday")).unwrap();
    std::fs::write(apart.join("Holiday").join("notes.txt"), b"notes").unwrap();
    test.complete_holiday(id, Instant::now());
    let failed = test.wait_for_state(id, TorrentState::NeedsAttention);
    let Some(TorrentError::MoveFailed { folder: to, detail }) = failed.problem else {
        panic!("{failed:?}");
    };
    assert_eq!(to, folder.display().to_string());
    assert!(detail.contains("beach.jpg"), "{detail}");
    assert!(
        folder.join("Holiday").join("notes.txt").exists(),
        "what could move stays moved"
    );
    assert_eq!(
        test.reopened().list()[0].state,
        TorrentState::NeedsAttention
    );

    test.write_holiday(&apart);
    std::fs::remove_file(apart.join("Holiday").join("notes.txt")).unwrap();
    test.torrents.try_again(id).unwrap();
    let finished = test.wait_for_state(id, TorrentState::Finished);
    assert_eq!(finished.download_folder, Some(folder.display().to_string()));
    assert!(
        folder
            .join("Holiday")
            .join("photos")
            .join("beach.jpg")
            .exists()
    );
}

#[test]
fn remove_with_files_deletes_them_in_both_folders_while_they_move() {
    let test = Test::new();
    let (apart, folder) = test.download_apart();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    test.complete_holiday(id, Instant::now());
    test.wait_for_state(id, TorrentState::NeedsAttention);
    test.write_holiday(&apart);
    test.write_holiday(&folder);
    test.torrents.remove(&[id], true).unwrap();
    assert_eq!(files_in(&apart), Vec::<String>::new());
    assert_eq!(files_in(&folder), Vec::<String>::new());
}

#[test]
fn remove_with_files_leaves_the_final_folder_alone_before_anything_moved_there() {
    let test = Test::new();
    let (apart, folder) = test.download_apart();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    test.torrents.stop(id).unwrap();
    test.write_holiday(&apart);
    // The same names, from before it: nothing of the torrent's is there yet.
    test.write_holiday(&folder);

    // The app started again, so the engine hasn't it.
    test.reopened().remove(&[id], true).unwrap();
    assert_eq!(files_in(&apart), Vec::<String>::new());
    assert_eq!(
        files_in(&folder),
        ["Holiday/notes.txt", "Holiday/photos/beach.jpg"]
    );
}

#[test]
fn files_left_out_are_never_deleted_by_remove_or_restart() {
    for (restart, loaded) in [(false, true), (false, false), (true, true), (true, false)] {
        let test = Test::new();
        let id = test.ready(UBUNTU);
        test.torrents.set_shared_files(id, &[1]).unwrap();
        test.torrents.start(id).unwrap();
        let folder = test.torrent_folder();
        test.write_holiday(&folder);
        std::fs::write(folder.join(format!(".{UBUNTU}.parts")), b"parts").unwrap();
        test.torrents.stop(id).unwrap();
        let list = if loaded {
            Arc::clone(&test.torrents)
        } else {
            test.reopened()
        };
        if restart {
            list.restart(id).unwrap();
        } else {
            list.remove(&[id], true).unwrap();
        }
        assert_eq!(
            files_in(&folder),
            ["Holiday/notes.txt"],
            "restart {restart}, loaded {loaded}"
        );
        assert!(
            !folder.join("Holiday").join("photos").exists(),
            "its empty folder goes"
        );
    }
}

#[test]
fn a_folder_apart_that_cant_be_made_falls_back_to_the_download_folders() {
    let test = Test::new();
    let (apart, folder) = test.download_apart();
    let blocked = test.folder.path().join("a file");
    std::fs::write(&blocked, b"not a folder").unwrap();
    test.settings
        .update(|settings| {
            settings.torrents.unfinished.folder =
                Some(blocked.join("inside").display().to_string());
        })
        .unwrap();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    let started = test.torrent(id);
    assert_eq!(started.download_folder, Some(apart.display().to_string()));
    assert_eq!(started.move_to, Some(folder.display().to_string()));
}

/// Windows alone lets a program hold a file so it can't be renamed, as the engine does a moment after it lets go.
#[cfg(windows)]
#[test]
fn a_move_stopped_by_a_close_goes_on_at_the_next_start() {
    use std::os::windows::fs::OpenOptionsExt;

    let test = Test::new();
    let (apart, folder) = test.download_apart();
    test.dont_seed();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    test.write_holiday(&apart);
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(apart.join("Holiday").join("photos").join("beach.jpg"))
        .unwrap();
    test.complete_holiday(id, Instant::now());
    assert_eq!(test.state_of(id), TorrentState::Moving);
    wait_until("the first file moved", || {
        folder.join("Holiday").join("notes.txt").exists()
    });
    test.torrents.shut_down();
    // The thread stops at its next try: what was saved is moving.
    thread::sleep(Duration::from_millis(600));
    drop(held);
    thread::sleep(Duration::from_millis(300));
    assert!(
        apart
            .join("Holiday")
            .join("photos")
            .join("beach.jpg")
            .exists()
    );

    let reopened = test.reopened();
    wait_until("it moved on", || {
        reopened
            .list()
            .iter()
            .any(|torrent| torrent.state == TorrentState::Finished)
    });
    assert!(
        folder
            .join("Holiday")
            .join("photos")
            .join("beach.jpg")
            .exists()
    );
    assert!(!apart.exists());
}
#[test]
fn unfinished_torrents_go_apart_to_start_with_in_a_folder_picked_only_by_its_full_path() {
    assert_eq!(
        crate::settings::TorrentSettings::default().unfinished,
        TorrentUnfinishedSettings {
            on: true,
            folder: None,
        },
        "on, on each torrent's own drive"
    );
    let test = Test::new();
    let options = test.torrents.options();
    let picked = test.folder.path().join("incoming").display().to_string();
    let saved = test
        .torrents
        .save_options(TorrentOptions {
            unfinished: TorrentUnfinishedSettings {
                on: true,
                folder: Some(format!("  {picked} ")),
            },
            ..options.clone()
        })
        .unwrap();
    assert_eq!(saved.unfinished.folder, Some(picked.clone()), "trimmed");
    assert!(matches!(
        test.torrents.save_options(TorrentOptions {
            unfinished: TorrentUnfinishedSettings {
                on: true,
                folder: Some("incoming".to_owned()),
            },
            ..options
        }),
        Err(DownloadError::InvalidTorrentSetting { setting }) if setting == "unfinished"
    ));
    assert_eq!(
        test.settings.get().torrents.unfinished.folder,
        Some(picked),
        "nothing changed"
    );
}

#[test]
fn pause_everything_puts_downloading_torrents_back_in_line_first_until_resumed() {
    let test = Test::new();
    test.dont_seed();
    let ids: Vec<i64> = (1..=5).map(|number| test.ready(&hash(number))).collect();
    for id in &ids {
        test.torrents.start(*id).unwrap();
    }
    test.engine.set(ids[0], |status| {
        status.done = 4;
        status.downloaded = 100;
    });
    test.torrents.tick(Instant::now());

    test.torrents.set_paused(true).unwrap();
    assert!(test.settings.get().paused.torrents, "saved at once");
    for id in &ids {
        let torrent = test.torrent(*id);
        assert_eq!(
            (torrent.state, torrent.hold),
            (TorrentState::Waiting, Some(Hold::Paused)),
            "#{id}"
        );
    }
    assert_eq!(
        test.torrent(ids[0]).progress.unwrap().downloaded,
        100,
        "what it downloaded is kept"
    );
    assert_eq!(test.torrents.running_count(), 0);
    let added = test.ready(&hash(6));
    test.torrents.start(added).unwrap();
    assert_eq!(
        test.torrent(added).hold,
        Some(Hold::Paused),
        "one started waits too"
    );
    test.torrents.stop(ids[4]).unwrap();
    assert_eq!(test.engine.started_ids(), ids[..3], "nothing else started");

    test.torrents.set_paused(false).unwrap();
    let states: Vec<TorrentState> = ids.iter().map(|id| test.state_of(*id)).collect();
    assert_eq!(
        states,
        [
            TorrentState::Downloading,
            TorrentState::Downloading,
            TorrentState::Downloading,
            TorrentState::Waiting,
            TorrentState::Stopped
        ],
        "those downloading before go on first; one stopped by hand stays stopped"
    );
    assert_eq!(test.engine.started_ids()[3..], ids[..3]);
    assert_eq!(
        lock(&test.engine.started)[3].resume_data,
        Some(resume_of(ids[0], 4)),
        "on from where it was"
    );
    assert_eq!(test.torrent(ids[3]).hold, None);
    assert_eq!(test.torrent(added).hold, None);
}

#[test]
fn paused_torrents_stay_paused_through_a_restart() {
    let test = Test::new();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    test.torrents.set_paused(true).unwrap();

    // As if the app had closed while paused.
    let reopened = test.reopened();
    let torrent = reopened
        .list()
        .into_iter()
        .find(|torrent| torrent.id == id)
        .unwrap();
    assert_eq!(
        (torrent.state, torrent.hold),
        (TorrentState::Waiting, Some(Hold::Paused))
    );
    assert_eq!(test.engine.started_ids(), [id], "it waits to be resumed");
    reopened.set_paused(false).unwrap();
    assert_eq!(test.engine.started_ids(), [id, id]);
}

#[test]
fn a_magnet_links_file_list_waits_while_the_torrents_are_paused() {
    let test = Test::new();
    test.torrents.set_paused(true).unwrap();
    test.torrents.add_magnets(&[magnet(UBUNTU)]).unwrap();
    let waiting = test.only();
    assert_eq!(
        (waiting.state, waiting.hold),
        (TorrentState::GettingFileList, Some(Hold::Paused))
    );
    thread::sleep(Duration::from_millis(50));
    assert_eq!(test.engine.reads_of(UBUNTU), 0, "not read while paused");

    test.torrents.set_paused(false).unwrap();
    let ready = test.wait_for_state(waiting.id, TorrentState::Ready);
    assert_eq!(ready.hold, None);
    assert_eq!(test.engine.reads_of(UBUNTU), 1);
}

#[test]
fn pause_everything_stops_seeding_without_counting_its_time_until_resumed() {
    let test = Test::new();
    test.set_seeding(SeedUntil::RatioOrTime, 1000, 60);
    let started = Instant::now();
    let id = test.complete(UBUNTU, started);
    test.engine.set(id, |status| status.uploaded = 5);
    test.torrents.tick(started + Duration::from_secs(10));
    assert_eq!(test.progress_of(id).seeded_seconds, 10);
    // More went up since the last look.
    test.engine.set(id, |status| status.uploaded = 7);

    test.torrents.set_seeding_paused(true).unwrap();
    assert!(test.settings.get().paused.seeding, "saved at once");
    let paused = test.torrent(id);
    assert_eq!(
        (paused.state, paused.hold),
        (TorrentState::Seeding, Some(Hold::Paused))
    );
    let kept = paused.progress.as_ref().unwrap();
    assert_eq!(kept.uploaded, 7);
    assert_eq!(
        (kept.upload_speed, kept.seeding_target.clone()),
        (
            0,
            Some(SeedingTarget::RatioOrTime {
                ratio_hundredths: 1000,
                seconds_left: 60 * 60 - 10
            })
        ),
        "it shares nothing, and still says when it stops"
    );
    assert!(
        lock(&test.engine.calls).ends_with(&[
            format!("pause {id}"),
            format!("resume data [{id}]"),
            format!("remove {id}")
        ]),
        "it leaves the engine as Stop Seeding takes it out: {:?}",
        lock(&test.engine.calls)
    );
    test.torrents.tick(started + Duration::from_secs(1000));
    let still = test.torrent(id);
    assert_eq!(still.state, TorrentState::Seeding);
    assert_eq!(
        still.progress.unwrap().seeded_seconds,
        10,
        "not counted while paused"
    );

    test.torrents.set_seeding_paused(false).unwrap();
    let job = lock(&test.engine.started).last().cloned().unwrap();
    assert_eq!(job.id, id);
    assert!(job.upload_only, "a seed never downloads");
    assert_eq!(job.resume_data, Some(resume_of(id, 12)), "nothing checked");
    assert_eq!(test.torrent(id).hold, None);
    test.torrents.tick(started + Duration::from_secs(1001));
    assert_eq!(
        test.torrent(id).progress.unwrap().uploaded,
        7,
        "its counts go on"
    );
}

#[test]
fn one_complete_while_seeding_is_paused_waits_to_seed_even_through_a_restart() {
    let test = Test::new();
    test.torrents.set_seeding_paused(true).unwrap();
    let id = test.complete(UBUNTU, Instant::now());
    let complete = test.torrent(id);
    assert_eq!(
        (complete.state, complete.hold),
        (TorrentState::Seeding, Some(Hold::Paused))
    );
    assert!(complete.finished_at.is_some());
    assert_eq!(
        lock(&test.engine.removed).as_slice(),
        [(id, false)],
        "it leaves the engine, its files kept"
    );
    wait_until("it's in the history", || {
        test.history.last_download(SITE, UBUNTU).unwrap().is_some()
    });

    let reopened = test.reopened();
    let after = reopened
        .list()
        .into_iter()
        .find(|torrent| torrent.id == id)
        .unwrap();
    assert_eq!(
        (after.state, after.hold),
        (TorrentState::Seeding, Some(Hold::Paused))
    );
    assert_eq!(
        test.engine.started_ids(),
        [id],
        "the next start doesn't seed it"
    );

    // Stop Seeding still finishes it, and Resume Seeding waits as well.
    reopened.stop_seeding(id).unwrap();
    assert_eq!(reopened.list()[0].state, TorrentState::Finished);
    reopened.resume_seeding(id).unwrap();
    let waiting = reopened.list().into_iter().next().unwrap();
    assert_eq!(
        (waiting.state, waiting.hold),
        (TorrentState::Seeding, Some(Hold::Paused))
    );
    assert_eq!(test.engine.started_ids(), [id]);

    reopened.set_seeding_paused(false).unwrap();
    assert_eq!(test.engine.started_ids(), [id, id]);
    assert!(lock(&test.engine.started)[1].upload_only);
}

#[test]
fn restart_deletes_what_a_download_has_and_starts_it_again_from_nothing() {
    let test = Test::new();
    let id = test.ready(UBUNTU);
    assert!(
        matches!(test.torrents.restart(id), Err(DownloadError::WrongState)),
        "nothing to restart before it starts"
    );
    test.torrents.start(id).unwrap();
    test.engine.set(id, |status| {
        status.done = 6;
        status.downloaded = 7;
        status.uploaded = 2;
    });
    test.torrents.tick(Instant::now());
    test.torrents.stop(id).unwrap();
    test.torrents.resume(id).unwrap();
    assert!(
        lock(&test.engine.started)[1].resume_data.is_some(),
        "resumed from what was kept"
    );

    test.torrents.restart(id).unwrap();
    assert_eq!(
        lock(&test.engine.removed).last(),
        Some(&(id, true)),
        "the engine lets go of its files"
    );
    assert_eq!(
        test.metadata_files(),
        [format!("{UBUNTU}.torrent")],
        "what was kept of it is forgotten"
    );
    let restarted = test.torrent(id);
    assert_eq!(
        restarted.state,
        TorrentState::Downloading,
        "back in line, and its turn came"
    );
    assert_eq!(
        restarted.download_folder,
        Some(test.torrent_folder().display().to_string())
    );
    let job = lock(&test.engine.started).last().cloned().unwrap();
    assert_eq!(job.resume_data, None, "from nothing");
    assert!(!job.upload_only);
    let progress = restarted.progress.unwrap();
    assert_eq!(
        (progress.done, progress.downloaded, progress.uploaded),
        (0, 0, 0),
        "its counts start over"
    );
    assert_eq!(test.reopened().list()[0].state, TorrentState::Downloading);
}

#[test]
fn restart_deletes_a_finished_torrents_files_and_records_it_again_once_complete() {
    let test = Test::new();
    test.dont_seed();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    test.complete_holiday(id, Instant::now());
    assert_eq!(test.state_of(id), TorrentState::Finished);
    wait_until("it's in the history", || {
        test.torrent(id).last_download.is_some()
    });

    test.write_holiday(&test.torrent_folder());
    test.torrents.restart(id).unwrap();
    assert_eq!(files_in(&test.torrent_folder()), Vec::<String>::new());
    let restarted = test.torrent(id);
    assert_eq!(restarted.state, TorrentState::Downloading);
    assert_eq!(restarted.finished_at, None);
    assert_eq!(lock(&test.engine.started).len(), 2);

    let downloads = || {
        test.history
            .page(&HistoryQuery::default(), 0, 10)
            .unwrap()
            .videos
            .iter()
            .map(|video| video.download_count)
            .sum::<u32>()
    };
    assert_eq!(downloads(), 1);
    test.complete_holiday(id, Instant::now());
    assert_eq!(test.state_of(id), TorrentState::Finished);
    wait_until("its second download is in the history", || downloads() == 2);
}

#[test]
fn a_torrent_complete_again_before_its_first_finishing_ended_gets_its_own_history_entry() {
    let test = Test::new();
    test.dont_seed();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    test.complete_holiday(id, Instant::now());
    let finishing = || lock(&test.torrents.state).finishing.len();
    wait_until("it's finished", || {
        test.torrent(id).last_download.is_some() && finishing() == 0
    });
    let history_id = || {
        lock(&test.torrents.state)
            .entries
            .iter()
            .find(|entry| entry.id == id)
            .and_then(|entry| entry.history_id)
    };
    let first = history_id();
    assert!(first.is_some());

    // Its finishing still runs, as with archives to unpack.
    lock(&test.torrents.state)
        .finishing
        .insert(id, finishing::Finishing::default());
    test.torrents.restart(id).unwrap();
    test.complete_holiday(id, Instant::now());
    assert_eq!(test.state_of(id), TorrentState::Finished);
    assert_eq!(history_id(), None);

    // What the thread does once it's done with the first one.
    test.torrents.finish_until_done(id);
    let second = history_id();
    assert!(second.is_some() && second != first, "{first:?} {second:?}");
    assert_eq!(finishing(), 0);
}

#[test]
fn restart_while_a_torrent_moves_deletes_its_files_in_both_folders() {
    let test = Test::new();
    let (apart, folder) = test.download_apart();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    // Only one of its files is there: the move stops partway.
    std::fs::create_dir_all(apart.join("Holiday")).unwrap();
    std::fs::write(apart.join("Holiday").join("notes.txt"), b"notes").unwrap();
    test.complete_holiday(id, Instant::now());
    test.wait_for_state(id, TorrentState::NeedsAttention);

    test.write_holiday(&apart);
    test.write_holiday(&folder);
    test.torrents.restart(id).unwrap();
    assert_eq!(files_in(&apart), Vec::<String>::new());
    assert_eq!(files_in(&folder), Vec::<String>::new());
    let restarted = test.torrent(id);
    assert_eq!(restarted.problem, None);
    assert_eq!(restarted.download_folder, Some(apart.display().to_string()));
    assert_eq!(restarted.move_to, Some(folder.display().to_string()));

    // Paused before its move, and out of the engine (the app started again): nothing of it is in its own folder yet,
    // so only the folder apart is deleted.
    test.torrents.stop(id).unwrap();
    let reopened = test.reopened();
    test.write_holiday(&apart);
    test.write_holiday(&folder);
    reopened.restart(id).unwrap();
    assert_eq!(files_in(&apart), Vec::<String>::new());
    assert_eq!(files_in(&folder).len(), 2);
}

impl Test {
    /// Unfinished torrents straight into their folders, in a download folder of the test's own: its "Torrent" folder.
    fn download_here(&self) -> PathBuf {
        let downloads = self.folder.path().join("downloads");
        self.settings
            .update(|settings| settings.downloads.folder = Some(downloads.display().to_string()))
            .unwrap();
        downloads.join("Torrent")
    }

    /// The holiday torrent started, its files written in its folder and complete: its ID.
    fn finished_holiday(&self, hash: &str) -> (i64, PathBuf) {
        let folder = self.download_here();
        let id = self.ready(hash);
        self.torrents.start(id).unwrap();
        self.write_holiday(&folder);
        self.complete_holiday(id, Instant::now());
        self.recorded(id);
        (id, folder)
    }

    /// Waits until a torrent complete is in the history, and done with.
    fn recorded(&self, id: i64) {
        wait_until("it's in the history", || {
            self.torrent(id).last_download.is_some()
                && !lock(&self.torrents.state).finishing.contains_key(&id)
        });
    }

    /// The paths the history has for a torrent's download, its first file's first.
    fn history_paths(&self) -> Vec<String> {
        let connection = self.database.lock();
        let mut paths: Vec<String> = connection
            .prepare("SELECT file_path FROM downloads")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let mut files: Vec<String> = connection
            .prepare("SELECT file_path FROM download_files ORDER BY position")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        paths.append(&mut files);
        paths
    }
}

#[test]
fn files_gone_from_a_finished_torrent_leave_it_to_history() {
    let test = Test::new();
    test.dont_seed();
    let (id, folder) = test.finished_holiday(UBUNTU);
    test.torrents.look_for_missing_files();
    assert_eq!(
        test.state_of(id),
        TorrentState::Finished,
        "nothing is missing"
    );

    // One file gone and another of another size: done with, it leaves Torrents, and History keeps it.
    std::fs::remove_file(folder.join("Holiday").join("notes.txt")).unwrap();
    std::fs::write(
        folder.join("Holiday").join("photos").join("beach.jpg"),
        b"beach",
    )
    .unwrap();
    test.torrents.look_for_missing_files();
    assert!(!listed(&test, id));
    assert!(!test.history_paths().is_empty());
    assert!(
        !test
            .metadata_files()
            .iter()
            .any(|file| file.starts_with(UBUNTU)),
        "its kept metadata goes with it"
    );
}

#[test]
fn locate_files_takes_the_folder_a_paused_downloads_files_moved_to() {
    let test = Test::new();
    let folder = test.download_here();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    test.engine.set(id, |status| {
        status.phase = EnginePhase::Downloading;
        status.done = 5;
    });
    test.torrents.tick(Instant::now());
    test.torrents.stop(id).unwrap();
    test.write_holiday(&folder);
    test.torrents.look_for_missing_files();
    assert_eq!(test.state_of(id), TorrentState::Stopped);
    let elsewhere = test.folder.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::rename(folder.join("Holiday"), elsewhere.join("Holiday")).unwrap();
    test.torrents.look_for_missing_files();
    assert_eq!(test.state_of(id), TorrentState::NeedsAttention);

    // A folder without them is refused, and nothing changes.
    let empty = test.folder.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let refused = test.torrents.locate(id, &empty.display().to_string());
    assert!(
        matches!(
            refused,
            Err(DownloadError::Torrent {
                error: TorrentError::NotLocated { .. }
            })
        ),
        "{refused:?}"
    );
    assert_eq!(test.state_of(id), TorrentState::NeedsAttention);

    // The torrent's own folder picked rather than the one holding it: its parent is taken, and it's paused.
    test.torrents
        .locate(id, &elsewhere.join("Holiday").display().to_string())
        .unwrap();
    let found = test.torrent(id);
    assert_eq!(found.state, TorrentState::Stopped);
    assert_eq!(found.problem, None);
    assert_eq!(found.download_folder, Some(elsewhere.display().to_string()));
}

#[test]
fn a_seed_whose_files_went_leaves_the_engine_and_torrents() {
    let test = Test::new();
    let folder = test.download_here();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    test.write_holiday(&folder);
    test.complete_holiday(id, Instant::now());
    assert_eq!(test.state_of(id), TorrentState::Seeding);
    test.recorded(id);

    std::fs::remove_dir_all(folder.join("Holiday")).unwrap();
    test.torrents.look_for_missing_files();
    assert!(!listed(&test, id));
    assert!(lock(&test.engine.removed).contains(&(id, false)));
    assert_eq!(test.torrents.running_count(), 0);
    assert!(matches!(
        test.torrents.locate(id, &folder.display().to_string()),
        Err(DownloadError::NotFound)
    ));
}

#[test]
fn files_gone_from_a_paused_download_need_attention_and_try_again_goes_on() {
    let test = Test::new();
    let folder = test.download_here();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    test.engine.set(id, |status| {
        status.phase = EnginePhase::Downloading;
        status.done = 5;
    });
    test.torrents.tick(Instant::now());
    test.torrents.stop(id).unwrap();
    // Nothing downloaded is there yet, and it had some: the whole of it went.
    test.torrents.look_for_missing_files();
    assert_eq!(test.state_of(id), TorrentState::NeedsAttention);
    assert!(matches!(
        test.torrent(id).problem,
        Some(TorrentError::FilesGone { .. })
    ));
    test.torrents.try_again(id).unwrap();
    assert_eq!(test.state_of(id), TorrentState::Downloading);
    test.torrents.stop(id).unwrap();

    // A file seen there before, gone.
    std::fs::create_dir_all(folder.join("Holiday")).unwrap();
    std::fs::write(folder.join("Holiday").join("notes.txt"), b"not").unwrap();
    test.torrents.look_for_missing_files();
    assert_eq!(
        test.state_of(id),
        TorrentState::Stopped,
        "a file half there"
    );
    std::fs::remove_file(folder.join("Holiday").join("notes.txt")).unwrap();
    test.torrents.look_for_missing_files();
    let gone = test.torrent(id);
    assert_eq!(gone.state, TorrentState::NeedsAttention);
    assert_eq!(
        gone.problem,
        Some(TorrentError::FilesGone {
            folder: folder.display().to_string(),
            detail: "Holiday/notes.txt".to_owned(),
        })
    );
}

#[test]
fn a_finished_torrents_files_move_to_the_folder_picked_with_what_was_unpacked_there() {
    let test = Test::new();
    test.dont_seed();
    let (id, folder) = test.finished_holiday(UBUNTU);
    std::fs::write(
        folder.join("Holiday").join("unpacked.txt"),
        b"out of an archive",
    )
    .unwrap();
    let elsewhere = test.folder.path().join("elsewhere");

    test.torrents
        .set_folder(id, Some(elsewhere.display().to_string()))
        .unwrap();
    let moved = test.wait_for_state(id, TorrentState::Finished);
    assert_eq!(moved.download_folder, Some(elsewhere.display().to_string()));
    assert_eq!(moved.move_to, None);
    assert_eq!(
        std::fs::read(elsewhere.join("Holiday").join("notes.txt")).unwrap(),
        b"notes"
    );
    assert!(
        elsewhere
            .join("Holiday")
            .join("photos")
            .join("beach.jpg")
            .exists()
    );
    assert!(elsewhere.join("Holiday").join("unpacked.txt").exists());
    assert!(
        !folder.join("Holiday").exists(),
        "its folder left nothing behind"
    );
    for path in test.history_paths() {
        assert!(
            Path::new(&path).starts_with(elsewhere.join("Holiday")),
            "{path}"
        );
    }
    let downloads: u32 = test
        .history
        .page(&HistoryQuery::default(), 0, 10)
        .unwrap()
        .videos
        .iter()
        .map(|video| video.download_count)
        .sum();
    assert_eq!(downloads, 1, "a move isn't recorded again");
}

#[test]
fn a_seed_moved_elsewhere_leaves_the_engine_and_seeds_again_from_there() {
    let test = Test::new();
    let folder = test.download_here();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    test.write_holiday(&folder);
    test.complete_holiday(id, Instant::now());
    assert_eq!(test.state_of(id), TorrentState::Seeding);
    test.recorded(id);
    let elsewhere = test.folder.path().join("elsewhere");

    test.torrents
        .set_folder(id, Some(elsewhere.display().to_string()))
        .unwrap();
    assert!(lock(&test.engine.removed).contains(&(id, false)));
    let seeding = test.wait_for_state(id, TorrentState::Seeding);
    assert_eq!(
        seeding.download_folder,
        Some(elsewhere.display().to_string())
    );
    let job = lock(&test.engine.started).last().cloned().unwrap();
    assert_eq!(job.folder, elsewhere);
    assert!(job.upload_only);
    assert!(job.resume_data.is_some(), "its files aren't checked again");
}

#[test]
fn a_paused_download_moves_what_it_has_and_stays_paused() {
    let test = Test::new();
    let folder = test.download_here();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    test.torrents.stop(id).unwrap();
    std::fs::create_dir_all(folder.join("Holiday")).unwrap();
    std::fs::write(folder.join("Holiday").join("notes.txt"), b"not").unwrap();
    let elsewhere = test.folder.path().join("elsewhere");

    test.torrents
        .set_folder(id, Some(elsewhere.display().to_string()))
        .unwrap();
    let moved = test.wait_for_state(id, TorrentState::Stopped);
    assert_eq!(moved.download_folder, Some(elsewhere.display().to_string()));
    assert_eq!(
        std::fs::read(elsewhere.join("Holiday").join("notes.txt")).unwrap(),
        b"not"
    );
    test.torrents.resume(id).unwrap();
    let job = lock(&test.engine.started).last().cloned().unwrap();
    assert_eq!(job.folder, elsewhere);
}

#[test]
fn a_download_moved_while_it_runs_goes_back_in_line_from_the_new_folder() {
    let test = Test::new();
    let folder = test.download_here();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    test.engine.set(id, |status| {
        status.phase = EnginePhase::Downloading;
        status.done = 3;
    });
    test.torrents.tick(Instant::now());
    std::fs::create_dir_all(folder.join("Holiday")).unwrap();
    std::fs::write(folder.join("Holiday").join("notes.txt"), b"not").unwrap();
    let elsewhere = test.folder.path().join("elsewhere");

    test.torrents
        .set_folder(id, Some(elsewhere.display().to_string()))
        .unwrap();
    wait_until("it runs again", || {
        lock(&test.engine.started)
            .last()
            .is_some_and(|job| job.folder == elsewhere)
    });
    let running = test.torrent(id);
    assert_eq!(
        running.download_folder,
        Some(elsewhere.display().to_string())
    );
    assert!(elsewhere.join("Holiday").join("notes.txt").exists());
}

#[test]
fn a_download_apart_only_changes_where_it_moves_once_complete() {
    let test = Test::new();
    let (apart, _) = test.download_apart();
    let id = test.ready(UBUNTU);
    test.torrents.start(id).unwrap();
    let elsewhere = test.folder.path().join("elsewhere");
    test.torrents
        .set_folder(id, Some(elsewhere.display().to_string()))
        .unwrap();
    let torrent = test.torrent(id);
    assert_eq!(torrent.state, TorrentState::Downloading);
    assert_eq!(torrent.download_folder, Some(apart.display().to_string()));
    assert_eq!(torrent.move_to, Some(elsewhere.display().to_string()));
    assert!(!lock(&test.engine.removed).contains(&(id, false)));
}

#[test]
fn a_name_taken_or_a_folder_inside_its_own_stops_the_move_before_anything_moves() {
    let test = Test::new();
    test.dont_seed();
    let (id, folder) = test.finished_holiday(UBUNTU);
    let elsewhere = test.folder.path().join("elsewhere");
    std::fs::create_dir_all(elsewhere.join("Holiday")).unwrap();
    let taken = test
        .torrents
        .set_folder(id, Some(elsewhere.display().to_string()));
    assert!(
        matches!(
            taken,
            Err(DownloadError::Torrent {
                error: TorrentError::NameTaken { .. }
            })
        ),
        "{taken:?}"
    );
    let inside = folder.join("Holiday").join("photos");
    let refused = test
        .torrents
        .set_folder(id, Some(inside.display().to_string()));
    assert!(
        matches!(
            refused,
            Err(DownloadError::Torrent {
                error: TorrentError::InsideItself { .. }
            })
        ),
        "{refused:?}"
    );
    let torrent = test.torrent(id);
    assert_eq!(torrent.state, TorrentState::Finished);
    assert_eq!(torrent.download_folder, Some(folder.display().to_string()));
    assert!(folder.join("Holiday").join("notes.txt").exists());
}

#[test]
fn torrents_left_in_files_missing_by_an_earlier_version_leave_for_history_at_launch() {
    let test = Test::new();
    test.dont_seed();
    let (id, _) = test.finished_holiday(UBUNTU);
    {
        let mut state = lock(&test.torrents.state);
        let entry = find(&mut state.entries, id).unwrap();
        entry.state = TorrentState::FilesMissing;
        entry.problem = Some(TorrentError::FilesMissing {
            detail: "Holiday/notes.txt".to_owned(),
            seeding: false,
        });
        test.torrents.store.update(entry).unwrap();
    }
    assert!(
        !test
            .reopened()
            .list()
            .iter()
            .any(|torrent| torrent.id == id)
    );
}

#[test]
fn bulk_set_rules_and_folders_update_eligible_and_skip_ineligible() {
    let test = Test::new();
    let folder = test.download_here();
    let target = test.folder.path().join("bulk_rule");
    let custom = test.folder.path().join("bulk_custom");
    test.settings
        .update(|settings| {
            settings.rules.list.push(FolderRule {
                id: "torrent-rule".to_owned(),
                name: "Torrents Target".to_owned(),
                manual: true,
                folder: target.display().to_string(),
                ..the_folder_rule()
            });
        })
        .unwrap();

    // Unstarted ready torrent
    let ready_id = test.ready(UBUNTU);
    // Started stopped torrent with files on disk (relocates when folder/rule changes)
    let stopped_id = test.ready(&hash(2));
    test.torrents.start(stopped_id).unwrap();
    test.torrents.stop(stopped_id).unwrap();
    std::fs::create_dir_all(folder.join("Holiday")).unwrap();
    std::fs::write(folder.join("Holiday").join("notes.txt"), b"notes").unwrap();
    // Not a torrent file (ineligible for placement change)
    test.torrents
        .add_file("bad.torrent", b"not bencode")
        .unwrap();
    let bad_id = test
        .torrents
        .list()
        .into_iter()
        .find(|torrent| torrent.name.as_deref() == Some("bad.torrent"))
        .unwrap()
        .id;

    let ids = [ready_id, ready_id, stopped_id, bad_id, 999_999];
    let rule_count = test
        .torrents
        .set_rules(&ids, Some("torrent-rule".to_owned()))
        .unwrap();
    assert_eq!(rule_count, 2, "only ready + stopped updated");
    assert_eq!(
        test.torrent(ready_id).rule_id.as_deref(),
        Some("torrent-rule")
    );
    let moved_by_rule = test.wait_for_state(stopped_id, TorrentState::Stopped);
    assert_eq!(moved_by_rule.rule_id.as_deref(), Some("torrent-rule"));
    assert_eq!(
        moved_by_rule.download_folder.as_deref(),
        Some(target.display().to_string().as_str())
    );
    assert_eq!(test.torrent(bad_id).rule_id, None);

    let folder_count = test
        .torrents
        .set_folders(&ids, Some(custom.display().to_string()))
        .unwrap();
    assert_eq!(folder_count, 2);
    assert_eq!(
        test.torrent(ready_id).folder.as_deref(),
        Some(custom.display().to_string().as_str())
    );
    let moved_by_folder = test.wait_for_state(stopped_id, TorrentState::Stopped);
    assert_eq!(
        moved_by_folder.folder.as_deref(),
        Some(custom.display().to_string().as_str())
    );
    assert_eq!(
        moved_by_folder.download_folder.as_deref(),
        Some(custom.display().to_string().as_str())
    );
    assert!(custom.join("Holiday").join("notes.txt").exists());
}

#[test]
fn bulk_lifecycle_methods_transition_only_eligible_torrents() {
    let test = Test::new();
    let _folder = test.download_here();
    let a = test.ready(&hash(10));
    let b = test.ready(&hash(11));
    let unpicked = test.ready(&hash(12));
    test.torrents.set_shared_files(unpicked, &[]).unwrap();
    // Waiting magnet read
    test.engine.hold(&hash(13));
    test.torrents.add_magnets(&[magnet(&hash(13))]).unwrap();
    let reading = test
        .torrents
        .list()
        .into_iter()
        .find(|torrent| torrent.info_hash.as_deref() == Some(hash(13).as_str()))
        .unwrap()
        .id;

    // start_many starts ready + marks reading start_when_read, skips unpicked
    assert_eq!(
        test.torrents
            .start_many(&[a, b, unpicked, reading, a])
            .unwrap(),
        3
    );
    assert_eq!(test.state_of(a), TorrentState::Downloading);
    assert_eq!(test.state_of(b), TorrentState::Downloading);
    assert_eq!(test.state_of(unpicked), TorrentState::Ready);
    assert!(test.torrent(reading).start_when_read);

    // stop_many pauses both downloading torrents, skips others
    assert_eq!(test.torrents.stop_many(&[a, b, unpicked]).unwrap(), 2);
    assert_eq!(test.state_of(a), TorrentState::Stopped);
    assert_eq!(test.state_of(b), TorrentState::Stopped);

    // resume_many resumes stopped torrents only
    assert_eq!(test.torrents.resume_many(&[a, b, unpicked]).unwrap(), 2);
    assert_eq!(test.state_of(a), TorrentState::Downloading);
    assert_eq!(test.state_of(b), TorrentState::Downloading);

    // Seeding stop_seeding_many and resume_seeding_many
    test.set_seeding(SeedUntil::Stopped, 100, 1);
    let s1 = test.complete(&hash(20), Instant::now());
    let s2 = test.complete(&hash(21), Instant::now());
    assert_eq!(test.state_of(s1), TorrentState::Seeding);
    assert_eq!(test.state_of(s2), TorrentState::Seeding);

    assert_eq!(test.torrents.stop_seeding_many(&[s1, s2, a]).unwrap(), 2);
    assert_eq!(test.state_of(s1), TorrentState::Finished);
    assert_eq!(test.state_of(s2), TorrentState::Finished);
    assert_eq!(test.torrents.resume_seeding_many(&[s1, s2, a]).unwrap(), 2);
    assert_eq!(test.state_of(s1), TorrentState::Seeding);
    assert_eq!(test.state_of(s2), TorrentState::Seeding);

    // try_again_many retries failed magnets while skipping healthy ones
    test.engine.answer(&hash(22), Err(no_peers()));
    test.torrents.add_magnets(&[magnet(&hash(22))]).unwrap();
    wait_until("failed read", || {
        test.torrents.list().into_iter().any(|torrent| {
            torrent.info_hash.as_deref() == Some(hash(22).as_str())
                && torrent.state == TorrentState::NeedsAttention
        })
    });
    let failed_id = test
        .torrents
        .list()
        .into_iter()
        .find(|torrent| torrent.info_hash.as_deref() == Some(hash(22).as_str()))
        .unwrap()
        .id;
    test.engine.hold(&hash(22));
    assert_eq!(test.torrents.try_again_many(&[failed_id, a]).unwrap(), 1);
    assert_eq!(test.state_of(failed_id), TorrentState::GettingFileList);
    test.engine.release(&hash(22));
}

fn write_zip_at(path: &Path, entries: &[(&str, &[u8])]) -> u64 {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    let mut writer = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, bytes) in entries {
        writer
            .start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut writer, bytes).unwrap();
    }
    writer.finish().unwrap();
    std::fs::metadata(path).unwrap().len()
}

fn pure_zip_contents(hash: &str, name: &str, rel_path: &str, size: u64) -> TorrentContents {
    TorrentContents {
        name: name.to_owned(),
        files: vec![TorrentFile {
            path: rel_path.to_owned(),
            size,
        }],
        ..holiday(Some(hash), None)
    }
}

fn wait_for_cleanup(test: &Test, id: i64) {
    test.recorded(id);
    wait_until("cleanup finishes", || {
        let state = lock(&test.torrents.state);
        let pending = state
            .entries
            .iter()
            .find(|entry| entry.id == id)
            .is_some_and(|entry| entry.cleanup_pending);
        !pending && !state.cleaning.contains_key(&id) && !state.finishing.contains_key(&id)
    });
}

#[test]
fn the_torrent_folder_places_torrents_their_unfinished_folder_and_split_archives() {
    let test = Test::new();
    let downloads = test.download_here().parent().unwrap().to_path_buf();
    let root = test.folder.path().join("Torrent Root");
    let ruled = test.folder.path().join("Rule Root");
    let dest = test.folder.path().join("Extracted");
    let shown = |path: &Path| Some(path.display().to_string());
    // Saved through Settings → Torrents: a folder that isn't a full path is refused.
    let refused = test.torrents.save_options(TorrentOptions {
        root: TorrentRoot::Folder {
            path: "Torrents".to_owned(),
        },
        ..test.torrents.options()
    });
    assert!(
        matches!(refused, Err(DownloadError::InvalidTorrentSetting { ref setting }) if setting == "root"),
        "{refused:?}"
    );
    let saved = test
        .torrents
        .save_options(TorrentOptions {
            root: TorrentRoot::Folder {
                path: format!(" {} ", root.display()),
            },
            unfinished: TorrentUnfinishedSettings {
                on: true,
                folder: None,
            },
            ..test.torrents.options()
        })
        .unwrap();
    assert_eq!(
        saved.root,
        TorrentRoot::Folder {
            path: root.display().to_string()
        }
    );
    assert_eq!(saved.download_folder, downloads.display().to_string());
    assert_eq!(
        Some(saved.default_unfinished_folder),
        shown(&root.join("Unfinished Torrents")),
        "Unfinished Torrents is in the torrent folder by default"
    );
    test.settings
        .update(|settings| {
            settings.rules.list.push(FolderRule {
                id: "extract-rule".to_owned(),
                name: "Extract".to_owned(),
                manual: true,
                folder: dest.display().to_string(),
                torrent_folder: Some(ruled.display().to_string()),
                ..the_folder_rule()
            });
        })
        .unwrap();

    // The catch-all's `{site}` is inside the torrent folder, and the torrent downloads apart in its Unfinished
    // Torrents.
    let plain = test.ready(&hash(60));
    test.torrents.start(plain).unwrap();
    let started = test.torrent(plain);
    assert_eq!(started.move_to, shown(&root.join("Torrent")));
    assert_eq!(
        started.download_folder,
        shown(&root.join("Unfinished Torrents"))
    );
    assert_eq!(started.extracted_to, None);

    // A folder picked that isn't a full path is inside the torrent folder.
    let picked = test.ready(&hash(61));
    test.torrents
        .set_folder(picked, Some("Picked".to_owned()))
        .unwrap();
    assert_eq!(test.torrent(picked).folder, shown(&root.join("Picked")));

    // A split archive seeds from its rule's torrent folder and unpacks into the rule's folder.
    let archive = test.ready_with(pure_zip_contents(
        &hash(62),
        "Bundle",
        "Pack/bundle.zip",
        10,
    ));
    test.torrents
        .set_rule(archive, Some("extract-rule".to_owned()))
        .unwrap();
    test.torrents.start(archive).unwrap();
    let started = test.torrent(archive);
    assert_eq!(started.move_to, shown(&ruled));
    assert_eq!(
        started.download_folder,
        shown(&ruled.join("Unfinished Torrents"))
    );
    assert_eq!(started.extracted_to, shown(&dest));

    // Use Download Folder follows the download folder as it is when a torrent starts.
    test.settings
        .update(|settings| settings.torrents.root = TorrentRoot::DownloadFolder)
        .unwrap();
    let moved = test.folder.path().join("Elsewhere");
    test.settings
        .update(|settings| settings.downloads.folder = Some(moved.display().to_string()))
        .unwrap();
    let followed = test.ready(&hash(63));
    test.torrents.start(followed).unwrap();
    assert_eq!(
        test.torrent(followed).move_to,
        shown(&moved.join("Torrent"))
    );
    // Torrents started before keep their folders.
    assert_eq!(test.torrent(plain).move_to, shown(&root.join("Torrent")));
}

#[test]
fn pure_archive_torrent_with_unfinished_on_seeds_in_root_and_extracts_to_destination() {
    let test = Test::new();
    let _torrent_folder = test.download_here();
    let root = test.settings.get().downloads.resolved_folder();
    let dest = test.folder.path().join("ExtractedTarget");
    test.settings
        .update(|settings| {
            settings.torrents.unfinished.on = true;
            settings.rules.list.push(FolderRule {
                id: "extract-rule".to_owned(),
                name: "Extract Here".to_owned(),
                manual: true,
                folder: dest.display().to_string(),
                ..the_folder_rule()
            });
        })
        .unwrap();

    let rel = "Pack/bundle.zip";
    let temp_zip = test.folder.path().join("seed_src.zip");
    let size = write_zip_at(&temp_zip, &[("inside.txt", b"extracted content")]);
    let id = test.ready_with(pure_zip_contents(&hash(50), "Bundle", rel, size));
    test.torrents
        .set_rule(id, Some("extract-rule".to_owned()))
        .unwrap();
    test.torrents.start(id).unwrap();

    let started = test.torrent(id);
    let apart = PathBuf::from(started.download_folder.as_deref().unwrap());
    assert_ne!(apart, root);
    assert_eq!(
        started.move_to.as_deref(),
        Some(root.to_string_lossy().as_ref())
    );
    assert_eq!(
        started.extracted_to.as_deref(),
        Some(dest.to_string_lossy().as_ref())
    );

    std::fs::create_dir_all(apart.join("Pack")).unwrap();
    std::fs::copy(&temp_zip, apart.join("Pack").join("bundle.zip")).unwrap();

    test.engine.set(id, |status| {
        status.phase = EnginePhase::Complete;
        status.done = size;
        status.wanted = size;
    });
    test.torrents.tick(Instant::now());
    test.wait_for_state(id, TorrentState::Seeding);
    test.recorded(id);

    let seeding = test.torrent(id);
    assert_eq!(
        seeding.download_folder.as_deref(),
        Some(root.to_string_lossy().as_ref())
    );
    assert_eq!(
        seeding.extracted_to.as_deref(),
        Some(dest.to_string_lossy().as_ref())
    );
    assert!(
        root.join("Pack").join("bundle.zip").exists(),
        "archive seeds from root"
    );
    assert!(
        !dest.join("Pack").join("bundle.zip").exists(),
        "raw archive never copied to destination"
    );
    assert!(!dest.join("bundle.zip").exists());
    assert_eq!(
        std::fs::read_to_string(dest.join("inside.txt")).unwrap(),
        "extracted content"
    );
    assert_eq!(
        test.history_paths(),
        [
            dest.join("inside.txt").display().to_string(),
            dest.join("inside.txt").display().to_string(),
        ]
    );
    assert!(
        test.history
            .last_download(SITE, &hash(50))
            .unwrap()
            .is_some(),
        "Already Downloaded matches by torrent info hash"
    );
}

#[test]
fn pure_archive_torrent_with_unfinished_off_seeds_in_root_and_extracts_to_destination() {
    let test = Test::new();
    let _ = test.download_here();
    let root = test.settings.get().downloads.resolved_folder();
    let dest = test.folder.path().join("DirectDest");
    let size = write_zip_at(&root.join("solo.zip"), &[("pic.png", b"png-bytes")]);
    let id = test.ready_with(pure_zip_contents(&hash(51), "Solo", "solo.zip", size));
    test.torrents
        .set_folder(id, Some(dest.display().to_string()))
        .unwrap();
    test.torrents.start(id).unwrap();

    let started = test.torrent(id);
    assert_eq!(
        started.download_folder.as_deref(),
        Some(root.to_string_lossy().as_ref())
    );
    assert_eq!(started.move_to, None);
    assert_eq!(
        started.extracted_to.as_deref(),
        Some(dest.to_string_lossy().as_ref())
    );

    test.engine.set(id, |status| {
        status.phase = EnginePhase::Complete;
        status.done = size;
        status.wanted = size;
    });
    test.torrents.tick(Instant::now());
    test.wait_for_state(id, TorrentState::Seeding);
    test.recorded(id);

    assert!(root.join("solo.zip").exists());
    assert!(!dest.join("solo.zip").exists());
    assert_eq!(std::fs::read(dest.join("pic.png")).unwrap(), b"png-bytes");
}

#[test]
fn mixed_and_unpack_off_torrents_move_intact_without_splitting() {
    let test = Test::new();
    let _ = test.download_here();
    let dest = test.folder.path().join("MixedDest");

    // 1. Mixed torrent (archive + text)
    let mixed = TorrentContents {
        files: vec![
            TorrentFile {
                path: "Pack/a.zip".to_owned(),
                size: 10,
            },
            TorrentFile {
                path: "Pack/notes.txt".to_owned(),
                size: 5,
            },
        ],
        ..holiday(Some(&hash(52)), None)
    };
    let mixed_id = test.ready_with(mixed);
    test.torrents
        .set_folder(mixed_id, Some(dest.display().to_string()))
        .unwrap();
    test.torrents.start(mixed_id).unwrap();
    let t_mixed = test.torrent(mixed_id);
    assert_eq!(t_mixed.extracted_to, None);
    assert_eq!(
        t_mixed.download_folder.as_deref(),
        Some(dest.to_string_lossy().as_ref())
    );

    // 2. Pure-archive torrent with rule unpack = Off
    test.settings
        .update(|settings| {
            settings.rules.list.push(FolderRule {
                id: "no-unpack".to_owned(),
                name: "Keep Packed".to_owned(),
                manual: true,
                folder: dest.display().to_string(),
                unpack: Some(crate::rules::RuleUnpacking::Off),
                ..the_folder_rule()
            });
        })
        .unwrap();
    let pure_off_id = test.ready_with(pure_zip_contents(&hash(53), "Packed", "Packed.zip", 10));
    test.torrents
        .set_rule(pure_off_id, Some("no-unpack".to_owned()))
        .unwrap();
    test.torrents.start(pure_off_id).unwrap();
    let t_off = test.torrent(pure_off_id);
    assert_eq!(t_off.extracted_to, None);
    assert_eq!(
        t_off.download_folder.as_deref(),
        Some(dest.to_string_lossy().as_ref())
    );

    // 3. Pure-archive torrent with global unpack disabled
    test.settings
        .update(|settings| settings.downloads.unpack.enabled = false)
        .unwrap();
    let global_off_id = test.ready_with(pure_zip_contents(
        &hash(54),
        "GlobalOff",
        "GlobalOff.zip",
        10,
    ));
    test.torrents
        .set_folder(global_off_id, Some(dest.display().to_string()))
        .unwrap();
    test.torrents.start(global_off_id).unwrap();
    let t_global = test.torrent(global_off_id);
    assert_eq!(t_global.extracted_to, None);
    assert_eq!(
        t_global.download_folder.as_deref(),
        Some(dest.to_string_lossy().as_ref())
    );
}

#[test]
fn post_seeding_cleanup_honors_keep_recycle_bin_and_delete_when_quota_is_hit() {
    // Keep (default)
    {
        let test = Test::new();
        let _ = test.download_here();
        let root = test.settings.get().downloads.resolved_folder();
        let dest = test.folder.path().join("DestKeep");
        test.set_seeding(SeedUntil::RatioOrTime, 100, 60);
        let size = write_zip_at(&root.join("keep.zip"), &[("k.txt", b"k")]);
        let id = test.ready_with(pure_zip_contents(&hash(55), "Keep", "keep.zip", size));
        test.torrents
            .set_folder(id, Some(dest.display().to_string()))
            .unwrap();
        test.torrents.start(id).unwrap();
        test.engine.set(id, |s| {
            s.phase = EnginePhase::Complete;
            s.done = size;
            s.wanted = size;
        });
        test.torrents.tick(Instant::now());
        test.recorded(id);
        test.engine.set(id, |s| s.uploaded = size);
        test.torrents.tick(Instant::now());
        wait_for_cleanup(&test, id);
        let t = test.torrent(id);
        assert_eq!(t.state, TorrentState::Finished);
        assert!(!t.archives_cleaned);
        assert!(root.join("keep.zip").exists());
        test.torrents.resume_seeding(id).unwrap();
        assert_eq!(test.state_of(id), TorrentState::Seeding);
    }

    // RecycleBin
    {
        let test = Test::new();
        let _ = test.download_here();
        let root = test.settings.get().downloads.resolved_folder();
        let dest = test.folder.path().join("DestRecycle");
        test.settings
            .update(|s| {
                s.torrents.after_seeding_archives = crate::settings::AfterUnpacking::RecycleBin;
            })
            .unwrap();
        test.set_seeding(SeedUntil::RatioOrTime, 100, 60);
        let size = write_zip_at(&root.join("rec.zip"), &[("r.txt", b"r")]);
        let id = test.ready_with(pure_zip_contents(&hash(56), "Rec", "rec.zip", size));
        test.torrents
            .set_folder(id, Some(dest.display().to_string()))
            .unwrap();
        test.torrents.start(id).unwrap();
        test.engine.set(id, |s| {
            s.phase = EnginePhase::Complete;
            s.done = size;
            s.wanted = size;
        });
        test.torrents.tick(Instant::now());
        test.recorded(id);
        test.engine.set(id, |s| s.uploaded = size);
        test.torrents.tick(Instant::now());
        wait_for_cleanup(&test, id);

        let t = test.torrent(id);
        assert_eq!(t.state, TorrentState::Finished);
        assert!(t.archives_cleaned);
        assert!(!root.join("rec.zip").exists());
        assert_eq!(
            lock(&test.recycle_bin.recycled).as_slice(),
            [root.join("rec.zip")]
        );
        assert!(dest.join("r.txt").exists());
        test.torrents.look_for_missing_files();
        assert_eq!(
            test.state_of(id),
            TorrentState::Finished,
            "never marked FilesMissing"
        );
        assert!(matches!(
            test.torrents.resume_seeding(id),
            Err(DownloadError::WrongState)
        ));
    }

    // Delete (including empty torrent subfolder inside root, while root itself remains)
    {
        let test = Test::new();
        let _ = test.download_here();
        let root = test.settings.get().downloads.resolved_folder();
        let dest = test.folder.path().join("DestDelete");
        test.settings
            .update(|s| {
                s.torrents.after_seeding_archives = crate::settings::AfterUnpacking::Delete;
            })
            .unwrap();
        test.set_seeding(SeedUntil::RatioOrTime, 100, 60);
        let size = write_zip_at(&root.join("Nested").join("del.zip"), &[("d.txt", b"d")]);
        let id = test.ready_with(pure_zip_contents(&hash(57), "Del", "Nested/del.zip", size));
        test.torrents
            .set_folder(id, Some(dest.display().to_string()))
            .unwrap();
        test.torrents.start(id).unwrap();
        test.engine.set(id, |s| {
            s.phase = EnginePhase::Complete;
            s.done = size;
            s.wanted = size;
        });
        test.torrents.tick(Instant::now());
        test.recorded(id);
        test.engine.set(id, |s| s.uploaded = size);
        test.torrents.tick(Instant::now());
        wait_for_cleanup(&test, id);

        assert!(test.torrent(id).archives_cleaned);
        assert!(!root.join("Nested").exists(), "empty subfolder cleaned");
        assert!(root.exists(), "root download folder kept");
        assert!(dest.join("d.txt").exists());
    }
}

#[test]
fn post_seeding_cleanup_runs_right_after_unpacking_when_seeding_is_off() {
    let test = Test::new();
    let _ = test.download_here();
    let root = test.settings.get().downloads.resolved_folder();
    let dest = test.folder.path().join("DestNoSeed");
    test.settings
        .update(|s| {
            s.torrents.after_seeding_archives = crate::settings::AfterUnpacking::Delete;
        })
        .unwrap();
    test.dont_seed();
    let size = write_zip_at(&root.join("once.zip"), &[("file.txt", b"hello")]);
    let id = test.ready_with(pure_zip_contents(&hash(58), "Once", "once.zip", size));
    test.torrents
        .set_folder(id, Some(dest.display().to_string()))
        .unwrap();
    test.torrents.start(id).unwrap();
    test.engine.set(id, |s| {
        s.phase = EnginePhase::Complete;
        s.done = size;
        s.wanted = size;
    });
    test.torrents.tick(Instant::now());
    wait_for_cleanup(&test, id);

    let t = test.torrent(id);
    assert_eq!(t.state, TorrentState::Finished);
    assert!(t.archives_cleaned);
    assert!(!root.join("once.zip").exists());
    assert_eq!(
        std::fs::read_to_string(dest.join("file.txt")).unwrap(),
        "hello"
    );
}

#[test]
fn manual_stop_seeding_keeps_seeding_archive_intact_and_allows_resume() {
    let test = Test::new();
    let _ = test.download_here();
    let root = test.settings.get().downloads.resolved_folder();
    let dest = test.folder.path().join("DestStopSeed");
    test.settings
        .update(|s| {
            s.torrents.after_seeding_archives = crate::settings::AfterUnpacking::Delete;
        })
        .unwrap();
    test.set_seeding(SeedUntil::RatioOrTime, 100, 60);
    let size = write_zip_at(&root.join("manual.zip"), &[("m.txt", b"m")]);
    let id = test.ready_with(pure_zip_contents(&hash(59), "Manual", "manual.zip", size));
    test.torrents
        .set_folder(id, Some(dest.display().to_string()))
        .unwrap();
    test.torrents.start(id).unwrap();
    test.engine.set(id, |s| {
        s.phase = EnginePhase::Complete;
        s.done = size;
        s.wanted = size;
    });
    test.torrents.tick(Instant::now());
    test.recorded(id);
    assert_eq!(test.state_of(id), TorrentState::Seeding);

    test.torrents.stop_seeding(id).unwrap();
    let stopped = test.torrent(id);
    assert_eq!(stopped.state, TorrentState::Finished);
    assert!(!stopped.archives_cleaned);
    assert!(root.join("manual.zip").exists());
    test.torrents.resume_seeding(id).unwrap();
    assert_eq!(test.state_of(id), TorrentState::Seeding);
}

#[test]
fn failed_unpack_never_deletes_the_seeding_archive() {
    let test = Test::new();
    let _ = test.download_here();
    let root = test.settings.get().downloads.resolved_folder();
    let dest = test.folder.path().join("DestBroken");
    test.settings
        .update(|s| {
            s.torrents.after_seeding_archives = crate::settings::AfterUnpacking::Delete;
        })
        .unwrap();
    test.dont_seed();
    std::fs::create_dir_all(&root).unwrap();
    let bad_zip = root.join("broken.zip");
    std::fs::write(&bad_zip, b"not a valid zip archive").unwrap();
    let size = std::fs::metadata(&bad_zip).unwrap().len();
    let id = test.ready_with(pure_zip_contents(&hash(60), "Broken", "broken.zip", size));
    test.torrents
        .set_folder(id, Some(dest.display().to_string()))
        .unwrap();
    test.torrents.start(id).unwrap();
    test.engine.set(id, |s| {
        s.phase = EnginePhase::Complete;
        s.done = size;
        s.wanted = size;
    });
    test.torrents.tick(Instant::now());
    wait_for_cleanup(&test, id);

    let t = test.torrent(id);
    assert!(t.unpack_problem.is_some());
    assert!(!t.archives_cleaned);
    assert!(bad_zip.exists(), "archive preserved on unpack failure");
}

#[test]
fn relocating_while_seeding_moves_extracted_contents_and_leaves_archive_in_root() {
    let test = Test::new();
    let _ = test.download_here();
    let root = test.settings.get().downloads.resolved_folder();
    let dest_a = test.folder.path().join("RelocA");
    let dest_b = test.folder.path().join("RelocB");
    test.set_seeding(SeedUntil::Stopped, 100, 60);

    let size = write_zip_at(
        &root.join("pack.zip"),
        &[("one.txt", b"1"), ("two.txt", b"2")],
    );
    let id = test.ready_with(pure_zip_contents(&hash(61), "Reloc", "pack.zip", size));
    test.torrents
        .set_folder(id, Some(dest_a.display().to_string()))
        .unwrap();
    test.torrents.start(id).unwrap();
    test.engine.set(id, |s| {
        s.phase = EnginePhase::Complete;
        s.done = size;
        s.wanted = size;
    });
    test.torrents.tick(Instant::now());
    test.recorded(id);
    assert_eq!(test.state_of(id), TorrentState::Seeding);
    assert!(dest_a.join("pack").join("one.txt").exists());

    test.torrents
        .set_folder(id, Some(dest_b.display().to_string()))
        .unwrap();
    let relocated = test.torrent(id);
    assert_eq!(
        relocated.state,
        TorrentState::Seeding,
        "stays seeding uninterrupted"
    );
    assert_eq!(
        relocated.download_folder.as_deref(),
        Some(root.to_string_lossy().as_ref())
    );
    assert_eq!(
        relocated.extracted_to.as_deref(),
        Some(dest_b.to_string_lossy().as_ref())
    );
    assert!(
        root.join("pack.zip").exists(),
        "seeding archive stays in root"
    );
    assert!(!dest_a.join("pack").exists(), "old extracted folder moved");
    assert_eq!(
        std::fs::read_to_string(dest_b.join("pack").join("one.txt")).unwrap(),
        "1"
    );
    assert_eq!(
        test.history_paths(),
        [
            dest_b.join("pack").join("one.txt").display().to_string(),
            dest_b.join("pack").join("one.txt").display().to_string(),
            dest_b.join("pack").join("two.txt").display().to_string(),
        ]
    );
}

#[test]
fn pure_archive_bound_for_root_download_folder_unpacks_beside_and_cleans_up_after_seeding() {
    let test = Test::new();
    let _ = test.download_here();
    let root = test.settings.get().downloads.resolved_folder();
    test.settings
        .update(|s| {
            s.torrents.after_seeding_archives = crate::settings::AfterUnpacking::Delete;
        })
        .unwrap();
    test.set_seeding(SeedUntil::RatioOrTime, 100, 60);
    let size = write_zip_at(&root.join("same.zip"), &[("hello.txt", b"world")]);
    let id = test.ready_with(pure_zip_contents(&hash(62), "Same", "same.zip", size));
    // Pick root Download Folder explicitly so destination == root
    test.torrents
        .set_folder(id, Some(root.display().to_string()))
        .unwrap();
    test.torrents.start(id).unwrap();
    test.engine.set(id, |s| {
        s.phase = EnginePhase::Complete;
        s.done = size;
        s.wanted = size;
    });
    test.torrents.tick(Instant::now());
    test.recorded(id);
    assert_eq!(
        std::fs::read_to_string(root.join("hello.txt")).unwrap(),
        "world"
    );

    test.engine.set(id, |s| s.uploaded = size);
    test.torrents.tick(Instant::now());
    wait_for_cleanup(&test, id);

    assert!(test.torrent(id).archives_cleaned);
    assert!(!root.join("same.zip").exists());
    assert_eq!(
        std::fs::read_to_string(root.join("hello.txt")).unwrap(),
        "world"
    );
}

#[test]
fn renaming_a_torrent_that_followed_the_defaults_offers_its_new_rules_folder() {
    let test = Test::new();
    let _ = test.download_here();
    let rule = FolderRule {
        id: "trips".to_owned(),
        name: "Trips".to_owned(),
        enabled: true,
        manual: false,
        conditions: vec![RuleCondition {
            field: RuleField::Title,
            operator: RuleOperator::Contains,
            value: "trip".to_owned(),
            case_sensitive: false,
            join: ConditionJoin::All,
        }],
        join: ConditionJoin::All,
        folder: "D:\\Trips".to_owned(),
        folder_overrides: Vec::new(),
        file_name: String::new(),
        missing_values: MissingValues::StandIn,
        preset_id: None,
        download_right_away: None,
        unpack: None,
        seed: None,
        torrent_folder: None,
        take_browser: None,
        cookies_from: None,
        inspect_remote_zip: None,
    };
    test.settings
        .update(|settings| settings.rules.list.push(rule))
        .unwrap();

    let id = test.ready_with(holiday(Some(&hash(71)), None));
    let before = test.only().destination.unwrap().folder;
    assert_eq!(test.torrents.rename_move(id, "Holiday Pictures"), None);
    let offered = test.torrents.rename_move(id, "Road Trip").unwrap();
    assert_eq!(offered.folder, "D:\\Trips");
    assert_eq!(offered.rule_name, "Trips");

    // Declined before Start: it stays where it was going, pinned there.
    test.torrents
        .rename_following(id, "Road Trip", false)
        .unwrap();
    let kept = test.only();
    assert_eq!(kept.name.as_deref(), Some("Road Trip"));
    assert_eq!(
        kept.folder.as_deref(),
        Some(before.as_str()),
        "pinned where the rules had it"
    );
    assert_eq!(
        test.torrents.rename_move(id, "Another Trip"),
        None,
        "its folder is its own now"
    );

    // Accepted before Start: placed by its new name.
    let other = test.ready_with(holiday(Some(&hash(72)), None));
    test.torrents
        .rename_following(other, "Ski Trip", true)
        .unwrap();
    let accepted = test.torrent(other);
    assert_eq!(accepted.folder, None);
    assert_eq!(accepted.destination.unwrap().folder, "D:\\Trips");
}

#[test]
fn renames_torrents_before_start_in_engine_stopped_and_finished_with_history_sync() {
    let test = Test::new();
    let _ = test.download_here();

    // 1. Before Start (multi-file): rewrites entry name + shared file folder and forwards custom paths on start.
    let multi_id = test.ready_with(holiday(Some(&hash(70)), None));
    test.torrents.rename(multi_id, "Vacation Renamed").unwrap();
    let multi = test.torrent(multi_id);
    assert_eq!(multi.name.as_deref(), Some("Vacation Renamed"));
    assert_eq!(multi.custom_name.as_deref(), Some("Vacation Renamed"));
    let multi_paths: Vec<String> = multi
        .video
        .as_ref()
        .unwrap()
        .shared_files
        .iter()
        .map(|f| f.path.clone())
        .collect();
    assert!(
        multi_paths
            .iter()
            .all(|path| path.starts_with("Vacation Renamed/")),
        "paths rewritten: {multi_paths:?}"
    );
    test.torrents.start(multi_id).unwrap();
    let started_job = lock(&test.engine.started)
        .iter()
        .find(|j| j.id == multi_id)
        .unwrap()
        .clone();
    assert_eq!(started_job.file_paths, multi_paths);

    // 2. Active in engine: calls engine.rename_files + keep_resume_data.
    test.torrents.rename(multi_id, "Active Live").unwrap();
    assert!(
        lock(&test.engine.calls)
            .iter()
            .any(|c| c.starts_with(&format!("rename {multi_id} ["))),
        "engine.rename_files invoked"
    );
    assert_eq!(test.torrent(multi_id).name.as_deref(), Some("Active Live"));

    // 3. Single-file finished torrent on disk: renames file on disk, preserves extension, updates History.
    let single_contents = pure_zip_contents(&hash(71), "movie.mkv", "movie.mkv", 5);
    let single_id = test.ready_with(single_contents);
    test.torrents.start(single_id).unwrap();
    let dl_dir = PathBuf::from(test.torrent(single_id).download_folder.unwrap());
    std::fs::create_dir_all(&dl_dir).unwrap();
    std::fs::write(dl_dir.join("movie.mkv"), b"12345").unwrap();
    test.engine.set(single_id, |s| {
        s.phase = EnginePhase::Complete;
        s.done = 5;
        s.wanted = 5;
    });
    test.torrents.tick(Instant::now());
    test.recorded(single_id);
    test.torrents.stop_seeding(single_id).unwrap();
    assert_eq!(test.state_of(single_id), TorrentState::Finished);

    // Collision check rejects existing filename.
    std::fs::write(dl_dir.join("occupied.mkv"), b"x").unwrap();
    assert!(matches!(
        test.torrents.rename(single_id, "occupied"),
        Err(DownloadError::NameTaken { .. })
    ));

    test.torrents.rename(single_id, "Feature Film").unwrap();
    let expected_file = dl_dir.join("Feature Film.mkv");
    assert!(!dl_dir.join("movie.mkv").exists());
    assert!(expected_file.exists());
    assert_eq!(
        test.history_paths(),
        [
            expected_file.display().to_string(),
            expected_file.display().to_string(),
        ]
    );
    let page = test
        .history
        .page(&crate::history::HistoryQuery::default(), 0, 10)
        .unwrap();
    assert!(
        page.videos.iter().any(|v| v.video.title == "Feature Film"),
        "History video title synced"
    );

    // 4. Split pure-archive torrent: renames seeding archive and extracted destination folder & History.
    let split = Test::new();
    let _ = split.download_here();
    let split_root = split.settings.get().downloads.resolved_folder();
    let ext_dir = split.folder.path().join("ExtractedDest");
    split.set_seeding(SeedUntil::Stopped, 100, 60);
    let zip_size = write_zip_at(
        &split_root.join("release.zip"),
        &[("ep1.txt", b"1"), ("ep2.txt", b"2")],
    );
    let split_id = split.ready_with(pure_zip_contents(
        &hash(72),
        "Release",
        "release.zip",
        zip_size,
    ));
    split
        .torrents
        .set_folder(split_id, Some(ext_dir.display().to_string()))
        .unwrap();
    split.torrents.start(split_id).unwrap();
    split.engine.set(split_id, |s| {
        s.phase = EnginePhase::Complete;
        s.done = zip_size;
        s.wanted = zip_size;
    });
    split.torrents.tick(Instant::now());
    split.recorded(split_id);
    assert!(ext_dir.join("release").join("ep1.txt").exists());
    split.torrents.rename(split_id, "Season Pack").unwrap();
    assert!(ext_dir.join("Season Pack").join("ep1.txt").exists());
    assert!(ext_dir.join("Season Pack").join("ep2.txt").exists());
    assert_eq!(
        split.history_paths(),
        [
            ext_dir
                .join("Season Pack")
                .join("ep1.txt")
                .display()
                .to_string(),
            ext_dir
                .join("Season Pack")
                .join("ep1.txt")
                .display()
                .to_string(),
            ext_dir
                .join("Season Pack")
                .join("ep2.txt")
                .display()
                .to_string(),
        ]
    );
}

#[test]
fn resolves_primary_and_per_file_paths_only_for_completed_existing_torrent_files() {
    let test = Test::new();
    let dl_dir = test.download_here();
    let folder = dl_dir.join("Media Pack");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("01.mkv"), b"video1").unwrap();
    std::fs::write(folder.join("02.jpg"), b"img2").unwrap();
    let contents = TorrentContents {
        name: "Media Pack".to_owned(),
        files: vec![
            TorrentFile {
                path: "Media Pack/01.mkv".to_owned(),
                size: 6,
            },
            TorrentFile {
                path: "Media Pack/02.jpg".to_owned(),
                size: 4,
            },
            TorrentFile {
                path: "Media Pack/03.txt".to_owned(),
                size: 5,
            },
        ],
        ..holiday(Some(&hash(75)), None)
    };
    let id = test.ready_with(contents);
    test.torrents.set_shared_files(id, &[0, 1]).unwrap();
    assert!(matches!(
        test.torrents.primary_file_path(id),
        Err(DownloadError::WrongState)
    ));

    test.torrents.start(id).unwrap();
    // While downloading: file index 1 already complete, file index 0 still partial -> only index 1 resolves.
    test.engine.set(id, |s| {
        s.phase = EnginePhase::Downloading;
        s.done = 6;
        s.wanted = 10;
    });
    lock(&test.engine.file_bytes).insert(id, vec![2, 4, 0]);
    assert!(matches!(
        test.torrents.primary_file_path(id),
        Err(DownloadError::WrongState)
    ));
    assert!(matches!(
        test.torrents.file_path_at(id, 0),
        Err(DownloadError::WrongState)
    ));
    assert_eq!(
        test.torrents.file_path_at(id, 1).unwrap(),
        dl_dir.join("Media Pack").join("02.jpg")
    );
    assert!(matches!(
        test.torrents.file_path_at(id, 2),
        Err(DownloadError::WrongState)
    ));

    // Once Finished, both picked files appear in preview_entries and primary_file_path resolves the first existing one.
    test.engine.set(id, |s| {
        s.phase = EnginePhase::Complete;
        s.done = 10;
        s.wanted = 10;
    });
    lock(&test.engine.file_bytes).insert(id, vec![6, 4, 0]);
    test.torrents.tick(Instant::now());
    assert_eq!(
        test.torrents.primary_file_path(id).unwrap(),
        dl_dir.join("Media Pack").join("01.mkv")
    );
    assert_eq!(
        test.torrents.primary_open_target(id).unwrap(),
        dl_dir.join("Media Pack").join("01.mkv")
    );
    let (title, entries) = test.torrents.preview_entries(id).unwrap();
    assert_eq!(title, "Media Pack");
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].file_index, Some(0));
    assert_eq!(entries[1].file_index, Some(1));
}

#[test]
fn primary_open_target_skips_leading_nfo_or_ico_in_multifile_torrent() {
    let test = Test::new();
    test.dont_seed();
    let dl_dir = test.download_here().join("PackWithNfo");
    std::fs::create_dir_all(&dl_dir).unwrap();
    std::fs::write(dl_dir.join("00_readme.nfo"), b"nfo").unwrap();
    std::fs::write(dl_dir.join("icon.ico"), b"ico").unwrap();
    std::fs::write(dl_dir.join("episode.mp4"), b"12345678").unwrap();
    let contents = TorrentContents {
        name: "PackWithNfo".to_owned(),
        files: vec![
            TorrentFile {
                path: "PackWithNfo/00_readme.nfo".to_owned(),
                size: 3,
            },
            TorrentFile {
                path: "PackWithNfo/icon.ico".to_owned(),
                size: 3,
            },
            TorrentFile {
                path: "PackWithNfo/episode.mp4".to_owned(),
                size: 8,
            },
        ],
        ..holiday(Some(&hash(76)), None)
    };
    let id = test.ready_with(contents);
    test.torrents.start(id).unwrap();
    test.engine.set(id, |s| {
        s.phase = EnginePhase::Complete;
        s.done = 14;
        s.wanted = 14;
    });
    lock(&test.engine.file_bytes).insert(id, vec![3, 3, 8]);
    test.torrents.tick(Instant::now());

    // primary_file_path preserves torrent file order for Show in Folder; primary_open_target picks episode.mp4.
    assert_eq!(
        test.torrents.primary_file_path(id).unwrap(),
        dl_dir.join("00_readme.nfo")
    );
    assert_eq!(
        test.torrents.primary_open_target(id).unwrap(),
        dl_dir.join("episode.mp4")
    );
}

/// Whether a torrent is still in Torrents.
fn listed(test: &Test, id: i64) -> bool {
    lock(&test.torrents.state)
        .entries
        .iter()
        .any(|entry| entry.id == id)
}

#[test]
fn open_file_on_a_finished_torrent_whose_files_went_leaves_it_to_history_at_once() {
    let test = Test::new();
    test.dont_seed();
    let (id, folder) = test.finished_holiday(UBUNTU);
    std::fs::remove_dir_all(folder.join("Holiday")).unwrap();
    // Before the minute's look: Open File finds them gone, and it leaves Torrents now, its History entry kept.
    let opened = test.torrents.primary_file_path(id);
    assert!(
        matches!(
            opened,
            Err(DownloadError::Torrent {
                error: TorrentError::LeftForHistory
            })
        ),
        "{opened:?}"
    );
    assert!(!listed(&test, id));
    assert!(!test.history_paths().is_empty(), "History keeps it");
    assert!(matches!(
        test.torrents.primary_file_path(id),
        Err(DownloadError::NotFound)
    ));
}

#[test]
fn a_cleaned_archive_torrent_leaves_for_history_once_what_it_unpacked_went() {
    let test = Test::new();
    let _ = test.download_here();
    let root = test.settings.get().downloads.resolved_folder();
    let dest = test.folder.path().join("DestCleaned");
    test.settings
        .update(|s| {
            s.torrents.after_seeding_archives = crate::settings::AfterUnpacking::Delete;
        })
        .unwrap();
    test.dont_seed();
    let size = write_zip_at(
        &root.join("pack.zip"),
        &[("one.txt", b"one"), ("two.txt", b"two")],
    );
    let id = test.ready_with(pure_zip_contents(&hash(59), "Pack", "pack.zip", size));
    test.torrents
        .set_folder(id, Some(dest.display().to_string()))
        .unwrap();
    test.torrents.start(id).unwrap();
    test.engine.set(id, |s| {
        s.phase = EnginePhase::Complete;
        s.done = size;
        s.wanted = size;
    });
    test.torrents.tick(Instant::now());
    wait_for_cleanup(&test, id);
    assert!(test.torrent(id).archives_cleaned);
    let unpacked = test.torrents.primary_file_path(id).unwrap();
    assert!(unpacked.starts_with(&dest), "{}", unpacked.display());

    // Its archive is gone on purpose: what it unpacked is there, so it stays Finished, and its archive's own file
    // asked for says plainly it isn't there.
    test.torrents.look_for_missing_files();
    assert_eq!(test.state_of(id), TorrentState::Finished);
    let archive = test.torrents.file_path_at(id, 0);
    assert!(
        matches!(
            archive,
            Err(DownloadError::Torrent {
                error: TorrentError::FilesNotThere { .. }
            })
        ),
        "{archive:?}"
    );
    assert_eq!(test.state_of(id), TorrentState::Finished);

    // What it unpacked went (imported elsewhere, say): it leaves for History.
    let unpacked_files = walk(&dest);
    assert_eq!(unpacked_files.len(), 2);
    std::fs::remove_file(&unpacked_files[0]).unwrap();
    test.torrents.look_for_missing_files();
    assert!(!listed(&test, id));
    assert!(!test.history_paths().is_empty(), "History keeps it");
}

#[test]
fn open_file_on_a_cleaned_archive_torrent_whose_unpacked_files_went_leaves_it_to_history() {
    let test = Test::new();
    let _ = test.download_here();
    let root = test.settings.get().downloads.resolved_folder();
    let dest = test.folder.path().join("DestCleanedOpen");
    test.settings
        .update(|s| {
            s.torrents.after_seeding_archives = crate::settings::AfterUnpacking::Delete;
        })
        .unwrap();
    test.dont_seed();
    let size = write_zip_at(&root.join("solo.zip"), &[("solo.txt", b"solo")]);
    let id = test.ready_with(pure_zip_contents(&hash(60), "Solo", "solo.zip", size));
    test.torrents
        .set_folder(id, Some(dest.display().to_string()))
        .unwrap();
    test.torrents.start(id).unwrap();
    test.engine.set(id, |s| {
        s.phase = EnginePhase::Complete;
        s.done = size;
        s.wanted = size;
    });
    test.torrents.tick(Instant::now());
    wait_for_cleanup(&test, id);
    assert!(test.torrent(id).archives_cleaned);
    std::fs::remove_dir_all(&dest).unwrap();

    let shown = test.torrents.primary_file_path(id);
    assert!(
        matches!(
            shown,
            Err(DownloadError::Torrent {
                error: TorrentError::LeftForHistory
            })
        ),
        "{shown:?}"
    );
    assert!(!listed(&test, id));
}

#[test]
fn concurrent_pure_archive_torrents_unpacking_into_same_folder_do_not_mix_contents() {
    let test = Test::new();
    let _torrent_folder = test.download_here();
    let root = test.settings.get().downloads.resolved_folder();
    let dest = test.folder.path().join("Extracted");
    test.settings
        .update(|settings| {
            settings.rules.list.push(FolderRule {
                id: "extract-rule".to_owned(),
                name: "Extract Shared".to_owned(),
                manual: true,
                folder: dest.display().to_string(),
                ..the_folder_rule()
            });
        })
        .unwrap();

    let payload_a = vec![b'A'; 128 * 1024];
    let payload_b = vec![b'B'; 128 * 1024];
    let size_a = write_zip_at(
        &root.join("PackA").join("pack_a.zip"),
        &[("Pack A inside.txt", &payload_a), ("same.txt", b"from-a")],
    );
    let size_b = write_zip_at(
        &root.join("PackB").join("pack_b.zip"),
        &[("Pack B inside.txt", &payload_b), ("same.txt", b"from-b")],
    );

    let id_a = test.ready_with(pure_zip_contents(
        &hash(70),
        "Pack A",
        "PackA/pack_a.zip",
        size_a,
    ));
    let id_b = test.ready_with(pure_zip_contents(
        &hash(71),
        "Pack B",
        "PackB/pack_b.zip",
        size_b,
    ));
    for id in [id_a, id_b] {
        test.torrents
            .set_rule(id, Some("extract-rule".to_owned()))
            .unwrap();
        test.torrents.start(id).unwrap();
    }

    test.engine.set(id_a, |status| {
        status.phase = EnginePhase::Complete;
        status.done = size_a;
        status.wanted = size_a;
    });
    test.engine.set(id_b, |status| {
        status.phase = EnginePhase::Complete;
        status.done = size_b;
        status.wanted = size_b;
    });
    test.torrents.tick(Instant::now());

    test.wait_for_state(id_a, TorrentState::Seeding);
    test.wait_for_state(id_b, TorrentState::Seeding);
    test.recorded(id_a);
    test.recorded(id_b);

    let torrent_a = test.torrent(id_a);
    let torrent_b = test.torrent(id_b);
    assert_eq!(torrent_a.unpack_problem, None);
    assert_eq!(torrent_b.unpack_problem, None);

    // Smart unpacking puts each multi-file archive into its own folder rather than mixing into Pack A/.
    assert_eq!(
        std::fs::read(dest.join("pack_a").join("Pack A inside.txt")).unwrap(),
        payload_a
    );
    assert_eq!(
        std::fs::read(dest.join("pack_b").join("Pack B inside.txt")).unwrap(),
        payload_b
    );
    assert!(!dest.join("pack_a").join("Pack B inside.txt").exists());
    assert!(!dest.join("pack_b").join("Pack A inside.txt").exists());
    assert!(!dest.join(".tsundoku-unpacking").exists());
    assert!(!dest.join(format!(".tsundoku-unpacking-{id_a}")).exists());
    assert!(!dest.join(format!(".tsundoku-unpacking-{id_b}")).exists());

    // Now finish two concurrent single-file archives that unpack directly into the shared folder under Smart,
    // including a colliding filename (`same.txt`), to verify serialization of final placement.
    let solo_c = vec![b'C'; 128 * 1024];
    let solo_d = vec![b'D'; 128 * 1024];
    let size_c = write_zip_at(&root.join("solo_c.zip"), &[("same.txt", &solo_c)]);
    let size_d = write_zip_at(&root.join("solo_d.zip"), &[("same.txt", &solo_d)]);
    let id_c = test.ready_with(pure_zip_contents(&hash(72), "Solo C", "solo_c.zip", size_c));
    let id_d = test.ready_with(pure_zip_contents(&hash(73), "Solo D", "solo_d.zip", size_d));
    for id in [id_c, id_d] {
        test.torrents
            .set_rule(id, Some("extract-rule".to_owned()))
            .unwrap();
        test.torrents.start(id).unwrap();
    }
    test.engine.set(id_c, |status| {
        status.phase = EnginePhase::Complete;
        status.done = size_c;
        status.wanted = size_c;
    });
    test.engine.set(id_d, |status| {
        status.phase = EnginePhase::Complete;
        status.done = size_d;
        status.wanted = size_d;
    });
    test.torrents.tick(Instant::now());

    test.wait_for_state(id_c, TorrentState::Seeding);
    test.wait_for_state(id_d, TorrentState::Seeding);
    test.recorded(id_c);
    test.recorded(id_d);

    assert_eq!(test.torrent(id_c).unpack_problem, None);
    assert_eq!(test.torrent(id_d).unpack_problem, None);

    let first = std::fs::read(dest.join("same.txt")).unwrap();
    let second = std::fs::read(dest.join("same (2).txt")).unwrap();
    assert!(
        (first == solo_c && second == solo_d) || (first == solo_d && second == solo_c),
        "concurrent single-file archives must not overwrite or mix same.txt"
    );
    assert!(!dest.join(".tsundoku-unpacking").exists());
    assert!(!dest.join(format!(".tsundoku-unpacking-{id_c}")).exists());
    assert!(!dest.join(format!(".tsundoku-unpacking-{id_d}")).exists());
}

#[test]
fn blocks_all_torrent_starts_until_root_folder_is_chosen() {
    assert_eq!(
        crate::settings::TorrentSettings::default().root,
        TorrentRoot::NotChosen,
        "fresh installs start with TorrentRoot::NotChosen"
    );

    let test = Test::new();
    // Record hash 82 in History first (while root is chosen) so a later auto-start add stays manual.
    let completed = test.complete(&hash(82), Instant::now());
    wait_until("recorded in history", || {
        test.history
            .last_download(SITE, &hash(82))
            .unwrap()
            .is_some()
    });
    test.torrents.remove(&[completed], false).unwrap();

    test.settings
        .update(|settings| {
            settings.torrents.root = TorrentRoot::NotChosen;
            settings.adding.download_right_away = true;
        })
        .unwrap();

    // Even with a per-torrent folder and a matching folder rule carrying its own torrent_folder, starting is
    // blocked until the global Torrent Folder is chosen.
    let rule_root = test.folder.path().join("Rule Root");
    let custom_dir = test.folder.path().join("Custom Pick");
    test.settings
        .update(|settings| {
            settings.rules.list.push(FolderRule {
                id: "ruled-torrent".to_owned(),
                name: "Ruled".to_owned(),
                manual: true,
                folder: test.folder.path().join("Ruled Dest").display().to_string(),
                torrent_folder: Some(rule_root.display().to_string()),
                ..the_folder_rule()
            });
        })
        .unwrap();

    let manual_file = test.engine.torrent_file(holiday(Some(&hash(80)), None));
    test.torrents
        .add_file("Manual.torrent", &manual_file)
        .unwrap();
    let manual_id = test.only().id;
    test.torrents
        .set_folder(manual_id, Some(custom_dir.display().to_string()))
        .unwrap();
    test.torrents
        .set_rule(manual_id, Some("ruled-torrent".to_owned()))
        .unwrap();

    assert_eq!(
        test.torrents.start(manual_id),
        Err(DownloadError::TorrentRootNotChosen)
    );
    assert_eq!(
        test.torrents.start_many(&[manual_id]),
        Err(DownloadError::TorrentRootNotChosen)
    );
    assert!(!test.torrent(manual_id).start_when_read);

    // Pressing Start while a magnet's file list is still reading is also refused while NotChosen.
    test.engine.hold(&hash(81));
    test.torrents.add_magnets(&[magnet(&hash(81))]).unwrap();
    let reading_id = test
        .torrents
        .list()
        .into_iter()
        .find(|torrent| torrent.info_hash.as_deref() == Some(hash(81).as_str()))
        .unwrap()
        .id;
    assert_eq!(
        test.torrents.start(reading_id),
        Err(DownloadError::TorrentRootNotChosen)
    );
    assert!(!test.torrent(reading_id).start_when_read);
    test.engine.release(&hash(81));
    let read_manual = test.wait_for_state(reading_id, TorrentState::Ready);
    assert!(!read_manual.start_when_read);

    // Auto-start channels (copied, sent, opened, browser, watch folder) still add & read into Ready while NotChosen,
    // marked start_when_read = true instead of starting in the engine.
    test.torrents.catch(&[magnet(&hash(83))]).unwrap();
    test.torrents.add_sent(&[magnet(&hash(84))]).unwrap();
    test.torrents
        .add_opened(&Opened::Magnet(magnet(&hash(85))))
        .unwrap();
    let browser_bytes = test.engine.torrent_file(holiday(Some(&hash(86)), None));
    test.torrents
        .add_browser_file("Browser.torrent", &browser_bytes, false)
        .unwrap();
    test.torrents
        .add_browser_magnet(&magnet(&hash(87)), false)
        .unwrap();
    let duplicate_bytes = test.engine.torrent_file(holiday(Some(&hash(82)), None));
    test.torrents
        .add_browser_file("Duplicate.torrent", &duplicate_bytes, false)
        .unwrap();

    let watch_dir = test.folder.path().join("Watch");
    std::fs::create_dir_all(&watch_dir).unwrap();
    let opts = test.torrents.options();
    test.torrents
        .save_options(TorrentOptions {
            folder: TorrentFolderSettings {
                on: true,
                folder: Some(watch_dir.display().to_string()),
                recycle: false,
            },
            ..opts
        })
        .unwrap();
    test.torrents.look_in_folder(Instant::now());
    std::fs::write(
        watch_dir.join("Watched.torrent"),
        test.engine.torrent_file(holiday(Some(&hash(88)), None)),
    )
    .unwrap();
    test.torrents.look_in_folder(Instant::now());

    // Add one more auto-start torrent whose files get unticked before choosing root, so start_waiting_for_root
    // clears its start_when_read flag cleanly.
    let unticked_bytes = test.engine.torrent_file(holiday(Some(&hash(89)), None));
    test.torrents
        .add_browser_file("Unticked.torrent", &unticked_bytes, false)
        .unwrap();

    let id_for = |torrents: &Torrents, h: &str| {
        torrents
            .list()
            .into_iter()
            .find(|torrent| torrent.info_hash.as_deref() == Some(h))
            .unwrap()
            .id
    };
    let copied_id = id_for(&test.torrents, &hash(83));
    let sent_id = id_for(&test.torrents, &hash(84));
    let opened_id = id_for(&test.torrents, &hash(85));
    let browser_file_id = id_for(&test.torrents, &hash(86));
    let browser_mag_id = id_for(&test.torrents, &hash(87));
    let dup_id = id_for(&test.torrents, &hash(82));
    let watched_id = id_for(&test.torrents, &hash(88));
    let unticked_id = id_for(&test.torrents, &hash(89));
    test.torrents.set_shared_files(unticked_id, &[]).unwrap();

    for auto_id in [
        copied_id,
        sent_id,
        opened_id,
        browser_file_id,
        browser_mag_id,
        watched_id,
    ] {
        let ready = test.wait_for_state(auto_id, TorrentState::Ready);
        assert!(ready.start_when_read, "#{auto_id} held for root choice");
    }
    assert!(!test.torrent(dup_id).start_when_read);
    assert_eq!(
        test.engine.started_ids(),
        [completed],
        "nothing started while NotChosen"
    );

    // Reopening persists held start_when_read flags and still does not start anything.
    let reopened = test.reopened();
    for auto_id in [
        copied_id,
        sent_id,
        opened_id,
        browser_file_id,
        browser_mag_id,
        watched_id,
    ] {
        let torrent = reopened
            .list()
            .into_iter()
            .find(|torrent| torrent.id == auto_id)
            .unwrap();
        assert_eq!(torrent.state, TorrentState::Ready);
        assert!(torrent.start_when_read);
    }
    assert_eq!(test.engine.started_ids(), [completed]);

    // Choosing a root folder automatically starts every held auto-start torrent (with files picked), while leaving
    // manual torrents and History duplicates in Ready.
    let chosen_root = test.folder.path().join("Chosen Torrents");
    let opts = reopened.options();
    reopened
        .save_options(TorrentOptions {
            root: TorrentRoot::Folder {
                path: chosen_root.display().to_string(),
            },
            ..opts
        })
        .unwrap();

    let state_in = |id: i64| {
        reopened
            .list()
            .into_iter()
            .find(|torrent| torrent.id == id)
            .unwrap()
    };
    let mut downloading_count = 0usize;
    let mut waiting_count = 0usize;
    for auto_id in [
        copied_id,
        sent_id,
        opened_id,
        browser_file_id,
        browser_mag_id,
        watched_id,
    ] {
        let started = state_in(auto_id);
        match started.state {
            TorrentState::Downloading => downloading_count += 1,
            TorrentState::Waiting => waiting_count += 1,
            other => panic!("#{auto_id} expected Downloading or Waiting, got {other:?}"),
        }
        assert_eq!(
            started.download_folder,
            Some(chosen_root.join(SITE_NAME).display().to_string())
        );
    }
    assert_eq!((downloading_count, waiting_count), (3, 3));
    assert_eq!(state_in(manual_id).state, TorrentState::Ready);
    assert_eq!(state_in(reading_id).state, TorrentState::Ready);
    assert_eq!(state_in(dup_id).state, TorrentState::Ready);
    assert_eq!(state_in(unticked_id).state, TorrentState::Ready);
    assert!(!state_in(unticked_id).start_when_read);

    // Manual start now succeeds (queued behind the 3 active slots).
    reopened.start(manual_id).unwrap();
    assert_eq!(state_in(manual_id).state, TorrentState::Waiting);
}

#[test]
fn choosing_use_download_folder_also_releases_held_auto_start_torrents() {
    let test = Test::new();
    test.settings
        .update(|settings| {
            settings.torrents.root = TorrentRoot::NotChosen;
            settings.adding.download_right_away = true;
        })
        .unwrap();

    let bytes = test.engine.torrent_file(holiday(Some(&hash(90)), None));
    test.torrents
        .add_browser_file("Release.torrent", &bytes, false)
        .unwrap();
    let held_id = test.only().id;
    assert_eq!(test.state_of(held_id), TorrentState::Ready);
    assert!(test.torrent(held_id).start_when_read);
    assert!(test.engine.started_ids().is_empty());

    let opts = test.torrents.options();
    test.torrents
        .save_options(TorrentOptions {
            root: TorrentRoot::DownloadFolder,
            ..opts
        })
        .unwrap();

    assert_eq!(test.state_of(held_id), TorrentState::Downloading);
    assert!(!test.torrent(held_id).start_when_read);
}

/// Every file under a folder.
fn walk(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files.extend(walk(&path));
        } else {
            files.push(path);
        }
    }
    files
}
