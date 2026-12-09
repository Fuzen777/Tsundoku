//! Downloads through the real bridge, on this PC alone: two sessions listening on the loopback address only, without
//! the DHT, local discovery or port forwarding, one seeding files made here and one downloading them, connected
//! directly. Torrents of each kind (v1, hybrid, v2-only) are made from the files by libtorrent itself.

use std::fs;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use tsundoku_libtorrent::{
    Download, Kind, Phase, Session, Settings, Status, make_torrent, read_file,
};

const PIECE: u32 = 16 * 1024;

/// A session on this PC only: the loopback address, no DHT, no local discovery, no port forwarding.
fn local_session(upload_limit: Option<u64>) -> Session {
    Session::new(&Settings {
        listen_interfaces: "127.0.0.1:0".to_owned(),
        port_forwarding: false,
        dht: false,
        local_discovery: false,
        download_limit: None,
        upload_limit,
        require_encryption: false,
    })
    .expect("a session")
}

/// Bytes that differ from one file to the next, so a file put in another's place shows.
fn contents(seed: u32, size: usize) -> Vec<u8> {
    let mut state = seed.wrapping_mul(2_654_435_761).wrapping_add(1);
    (0..size)
        .map(|_| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (state >> 16) as u8
        })
        .collect()
}

/// A folder `name` in `parent` holding these files, by their path inside it.
fn folder_of(parent: &Path, name: &str, files: &[(&str, usize)]) -> PathBuf {
    let folder = parent.join(name);
    for (index, (path, size)) in files.iter().enumerate() {
        let file = folder.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, contents(index as u32 + 1, *size)).unwrap();
    }
    folder
}

fn wait_for(what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < limit, "timed out waiting until {what}");
        thread::sleep(Duration::from_millis(50));
    }
}

fn status(session: &Session, key: i64) -> Status {
    session
        .statuses()
        .into_iter()
        .find(|status| status.key == key)
        .unwrap_or_else(|| panic!("no download {key}"))
}

/// Every file under a folder, as paths inside it with "/", sorted.
fn files_under(folder: &Path) -> Vec<String> {
    fn walk(root: &Path, folder: &Path, found: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, found);
            } else {
                let inside = path.strip_prefix(root).unwrap().to_string_lossy();
                found.push(inside.replace('\\', "/"));
            }
        }
    }
    let mut found = Vec::new();
    walk(folder, folder, &mut found);
    found.sort();
    found
}

/// A seeder of `torrent`, whose files are in `parent`, once it has checked them; with its address.
fn seeder(torrent: &[u8], parent: &Path, upload_limit: Option<u64>) -> (Session, SocketAddr) {
    let session = local_session(upload_limit);
    let wanted = vec![true; read_file(torrent).unwrap().files.len()];
    session
        .start(&Download {
            key: 1,
            metadata: torrent,
            folder: parent,
            wanted: &wanted,
            trackers: &[],
        })
        .expect("seeding starts");
    wait_for(
        "the seeder has checked its files",
        Duration::from_secs(30),
        || status(&session, 1).phase == Phase::Complete,
    );
    let mut port = None;
    wait_for("the seeder listens", Duration::from_secs(10), || {
        port = session.listen_port();
        port.is_some()
    });
    (
        session,
        SocketAddr::from((Ipv4Addr::LOCALHOST, port.unwrap())),
    )
}

/// Starts downloading `torrent` into `folder`, from the seeder at `peer`, as `key`.
fn start_downloading(
    session: &Session,
    key: i64,
    torrent: &[u8],
    folder: &Path,
    wanted: &[bool],
    peer: SocketAddr,
) {
    session
        .start(&Download {
            key,
            metadata: torrent,
            folder,
            wanted,
            trackers: &[],
        })
        .expect("the download starts");
    session.connect_peer(key, peer);
}

const ALBUM: [(&str, usize); 3] = [
    ("01 Intro.flac", 40_000),
    ("02 Theme.flac", 70_000),
    ("Cover/front.jpg", 5_000),
];

#[test]
fn downloads_v1_hybrid_and_v2_only_torrents_from_a_peer_on_this_pc() {
    for kind in [Kind::V1, Kind::Hybrid, Kind::V2] {
        let source = tempfile::tempdir().unwrap();
        let album = folder_of(source.path(), "Album", &ALBUM);
        let torrent = make_torrent(&album, kind, PIECE, false).unwrap();
        let read = read_file(&torrent).unwrap();
        assert_eq!(read.v1.is_some(), kind != Kind::V2, "{kind:?}");
        assert_eq!(read.v2.is_some(), kind != Kind::V1, "{kind:?}");
        let (_seeding, peer) = seeder(&torrent, source.path(), None);

        let target = tempfile::tempdir().unwrap();
        let session = local_session(None);
        start_downloading(&session, 7, &torrent, target.path(), &[true; 3], peer);
        wait_for("the download is complete", Duration::from_secs(60), || {
            status(&session, 7).phase == Phase::Complete
        });
        let done = status(&session, 7);
        assert_eq!(done.done, done.wanted, "{kind:?}");
        assert_eq!(done.wanted, 115_000, "{kind:?}");
        assert!(done.downloaded >= 115_000, "{kind:?}: {done:?}");
        for (index, (path, size)) in ALBUM.iter().enumerate() {
            assert_eq!(
                fs::read(target.path().join("Album").join(path)).unwrap(),
                contents(index as u32 + 1, *size),
                "{kind:?}: {path}"
            );
        }
        assert_eq!(
            files_under(target.path()),
            [
                "Album/01 Intro.flac",
                "Album/02 Theme.flac",
                "Album/Cover/front.jpg"
            ],
            "{kind:?}: nothing else beside them"
        );
        assert_eq!(
            session.file_progress(7),
            Some(vec![40_000, 70_000, 5_000]),
            "{kind:?}"
        );
        session.close();
    }
}

#[test]
fn a_file_left_out_is_never_written_and_remove_takes_everything() {
    // Files that pieces overlap: the first piece holds all of the first file and the start of the second, the second
    // piece the rest of the second and the start of the third.
    let files = [("a.bin", 10_000), ("b.bin", 10_000), ("c.bin", 20_000)];
    let source = tempfile::tempdir().unwrap();
    let folder = folder_of(source.path(), "Overlap", &files);
    let torrent = make_torrent(&folder, Kind::V1, PIECE, false).unwrap();
    let (_seeding, peer) = seeder(&torrent, source.path(), None);

    let target = tempfile::tempdir().unwrap();
    let session = local_session(None);
    start_downloading(
        &session,
        3,
        &torrent,
        target.path(),
        &[true, false, true],
        peer,
    );
    wait_for(
        "the files wanted are complete",
        Duration::from_secs(60),
        || status(&session, 3).phase == Phase::Complete,
    );
    let done = status(&session, 3);
    assert_eq!(
        (done.done, done.wanted),
        (30_000, 30_000),
        "only the files wanted count"
    );
    assert_eq!(
        fs::read(target.path().join("Overlap").join("a.bin")).unwrap(),
        contents(1, 10_000)
    );
    assert_eq!(
        fs::read(target.path().join("Overlap").join("c.bin")).unwrap(),
        contents(3, 20_000)
    );
    let on_disk = files_under(target.path());
    assert!(
        !on_disk.contains(&"Overlap/b.bin".to_owned()),
        "the file left out isn't written: {on_disk:?}"
    );
    // What libtorrent says of the file left out: the parts of the pieces it shares with the files wanted. The core
    // never shows it as downloaded.
    let progress = session.file_progress(3).unwrap();
    assert_eq!((progress[0], progress[2]), (10_000, 20_000));
    println!("on disk: {on_disk:?}; progress {progress:?}");

    session.remove(3, true).expect("its files are deleted");
    assert!(session.statuses().is_empty());
    assert_eq!(
        files_under(target.path()),
        Vec::<String>::new(),
        "nothing left behind, the pieces kept for the file left out included"
    );
    assert!(!target.path().join("Overlap").exists(), "nor its folder");
}

#[test]
fn pauses_and_resumes_partway() {
    let files = [("big.bin", 6 * 1024 * 1024)];
    let source = tempfile::tempdir().unwrap();
    let folder = folder_of(source.path(), "Slow", &files);
    let torrent = make_torrent(&folder, Kind::Hybrid, 64 * 1024, false).unwrap();
    // The seeder uploads 1 MB a second, so the download takes a few seconds.
    let (_seeding, peer) = seeder(&torrent, source.path(), Some(1024 * 1024));

    let target = tempfile::tempdir().unwrap();
    let session = local_session(None);
    start_downloading(&session, 5, &torrent, target.path(), &[true], peer);
    wait_for("some of it is downloaded", Duration::from_secs(30), || {
        status(&session, 5).done > 0
    });
    let peers = session.peers(5);
    assert_eq!(peers.len(), 1, "{peers:?}");
    assert_eq!(peers[0].address, peer.to_string(), "the seeder");
    assert!(peers[0].client.contains("libtorrent"), "{peers:?}");
    assert!(
        (peers[0].progress - 1.0).abs() < f32::EPSILON,
        "it has the whole torrent"
    );
    session.pause(5);
    wait_for("it's paused", Duration::from_secs(10), || {
        status(&session, 5).phase == Phase::Paused
    });
    let paused = status(&session, 5);
    assert!(paused.done < paused.wanted, "{paused:?}");
    thread::sleep(Duration::from_secs(2));
    let later = status(&session, 5);
    assert_eq!(later.download_rate, 0, "nothing moves while paused");
    assert_eq!(later.peers, 0, "its peers are let go");

    session.resume(5);
    session.connect_peer(5, peer);
    wait_for("it's complete", Duration::from_secs(60), || {
        status(&session, 5).phase == Phase::Complete
    });
    // Complete only once it's all written: read at once, the file is whole.
    let got = fs::read(target.path().join("Slow").join("big.bin")).unwrap();
    let wanted = contents(1, 6 * 1024 * 1024);
    let first_difference = got
        .iter()
        .zip(&wanted)
        .position(|(got, wanted)| got != wanted);
    assert_eq!(
        (got.len(), first_difference),
        (wanted.len(), None),
        "the file as the seeder has it: {:?}",
        status(&session, 5)
    );
}

#[test]
fn deletes_the_files_of_a_torrent_it_no_longer_has() {
    let source = tempfile::tempdir().unwrap();
    let album = folder_of(source.path(), "Album", &ALBUM);
    let torrent = make_torrent(&album, Kind::V2, PIECE, false).unwrap();
    let (_seeding, peer) = seeder(&torrent, source.path(), None);

    let target = tempfile::tempdir().unwrap();
    let session = local_session(None);
    start_downloading(
        &session,
        9,
        &torrent,
        target.path(),
        &[true, true, false],
        peer,
    );
    wait_for("it's complete", Duration::from_secs(60), || {
        status(&session, 9).phase == Phase::Complete
    });
    // Taken out of the session, as a finished torrent is, with its files kept.
    session.remove(9, false).unwrap();
    assert_eq!(
        files_under(target.path()),
        ["Album/01 Intro.flac", "Album/02 Theme.flac"]
    );
    // A file of the person's own beside them stays.
    fs::write(target.path().join("Album").join("notes.txt"), "mine").unwrap();

    session
        .delete_files(&torrent, target.path())
        .expect("its files are deleted");
    assert_eq!(files_under(target.path()), ["Album/notes.txt"]);
}
