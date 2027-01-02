//! Downloads through the real bridge, on this PC alone: two sessions listening on the loopback address only, without
//! the DHT, local discovery or port forwarding, one seeding files made here and one downloading them, connected
//! directly. Torrents of each kind (v1, hybrid, v2-only) are made from the files by libtorrent itself.

use std::collections::HashSet;
use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use tsundoku_libtorrent::{
    Download, Encryption, Forwarding, Kind, Phase, Piece, Proxy, Session, Settings, Status,
    TrackerAnswer, make_torrent, read_file,
};

const PIECE: u32 = 16 * 1024;
const TEST_FIRST_PORT: u16 = 20_000;
const TEST_LAST_PORT: u16 = 49_151;

struct PortPool {
    next: u16,
    used: HashSet<u16>,
}

fn port_pool() -> &'static Mutex<PortPool> {
    static PORT_POOL: OnceLock<Mutex<PortPool>> = OnceLock::new();
    PORT_POOL.get_or_init(|| {
        let span = u64::from(TEST_LAST_PORT - TEST_FIRST_PORT) + 1;
        let offset = u16::try_from(RandomState::new().build_hasher().finish() % span).unwrap_or(0);
        Mutex::new(PortPool {
            next: TEST_FIRST_PORT + offset,
            used: HashSet::new(),
        })
    })
}

fn can_bind_tcp_and_udp(address: Ipv4Addr, port: u16) -> bool {
    TcpListener::bind((address, port)).is_ok() && UdpSocket::bind((address, port)).is_ok()
}

fn advance_port(port: u16) -> u16 {
    if port >= TEST_LAST_PORT {
        TEST_FIRST_PORT
    } else {
        port + 1
    }
}

/// Picks an unused port in `TEST_FIRST_PORT..=TEST_LAST_PORT` that binds on both TCP and UDP for `address`.
fn free_port_on(address: Ipv4Addr) -> u16 {
    let mut pool = port_pool().lock().unwrap();
    let total = usize::from(TEST_LAST_PORT - TEST_FIRST_PORT) + 1;
    for _ in 0..total {
        let port = pool.next;
        pool.next = advance_port(port);
        if pool.used.contains(&port) {
            continue;
        }
        if can_bind_tcp_and_udp(address, port) {
            pool.used.insert(port);
            return port;
        }
    }
    panic!("no free TCP+UDP port found on {address} in {TEST_FIRST_PORT}..={TEST_LAST_PORT}");
}

/// Reserves an adjacent pair `(port, port + 1)` that both bind cleanly on TCP and UDP for `address`.
fn free_port_pair_on(address: Ipv4Addr) -> u16 {
    let mut pool = port_pool().lock().unwrap();
    let total = usize::from(TEST_LAST_PORT - TEST_FIRST_PORT) + 1;
    for _ in 0..total {
        let port = pool.next;
        pool.next = advance_port(port);
        if port >= TEST_LAST_PORT {
            continue;
        }
        let next = port + 1;
        if pool.used.contains(&port) || pool.used.contains(&next) {
            continue;
        }
        if can_bind_tcp_and_udp(address, port) && can_bind_tcp_and_udp(address, next) {
            pool.used.insert(port);
            pool.used.insert(next);
            return port;
        }
    }
    panic!("no free TCP+UDP port pair found on {address} in {TEST_FIRST_PORT}..={TEST_LAST_PORT}");
}

/// A session on this PC only: the loopback address, no DHT, no local discovery, no port forwarding, its speed limits
/// holding on the loopback address too.
fn local_session(upload_limit: Option<u64>) -> Session {
    Session::new(&local_settings(upload_limit)).expect("a session")
}

fn local_settings_on(address: Ipv4Addr, port: u16, upload_limit: Option<u64>) -> Settings {
    Settings {
        listen_interfaces: format!("{address}:{port}"),
        upload_limit,
        limit_local_peers: true,
        ..Settings::default()
    }
}

fn local_settings(upload_limit: Option<u64>) -> Settings {
    local_settings_on(
        Ipv4Addr::LOCALHOST,
        free_port_on(Ipv4Addr::LOCALHOST),
        upload_limit,
    )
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

fn wait_for_with(
    what: &str,
    limit: Duration,
    mut done: impl FnMut() -> bool,
    on_timeout: impl FnOnce() -> String,
) {
    let started = Instant::now();
    while !done() {
        assert!(
            started.elapsed() < limit,
            "timed out waiting until {what}: {}",
            on_timeout()
        );
        thread::sleep(Duration::from_millis(50));
    }
}

fn wait_for_port(session: &Session, what: &str, limit: Duration) -> u16 {
    let mut port = None;
    wait_for_with(
        what,
        limit,
        || {
            port = session.listen_port();
            port.is_some()
        },
        || format!("{:?}", session.network()),
    );
    port.unwrap()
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
    seeder_with(&local_settings(upload_limit), torrent, parent)
}

/// A seeder as `seeder` has it, running with these settings, which say on which of the loopback addresses it listens
/// (127.0.0.1, 127.0.0.2…): libtorrent takes peers at one address for one peer.
fn seeder_with(settings: &Settings, torrent: &[u8], parent: &Path) -> (Session, SocketAddr) {
    let session = Session::new(settings).expect("a session");
    let wanted = vec![true; read_file(torrent).unwrap().files.len()];
    session
        .start(&Download {
            key: 1,
            metadata: torrent,
            folder: parent,
            wanted: &wanted,
            trackers: &[],
            resume_data: None,
            upload_only: false,
            file_paths: &[],
        })
        .expect("seeding starts");
    wait_for(
        "the seeder has checked its files",
        Duration::from_secs(30),
        || status(&session, 1).phase == Phase::Complete,
    );
    let port = wait_for_port(&session, "the seeder listens", Duration::from_secs(10));
    let address = settings
        .listen_interfaces
        .rsplit_once(':')
        .and_then(|(address, _)| address.parse::<Ipv4Addr>().ok())
        .unwrap_or(Ipv4Addr::LOCALHOST);
    (session, SocketAddr::from((address, port)))
}

/// `local_settings` on another of the loopback addresses, 127.0.0.`last`.
fn loopback_settings(last: u8, upload_limit: Option<u64>) -> Settings {
    let address = Ipv4Addr::new(127, 0, 0, last);
    local_settings_on(address, free_port_on(address), upload_limit)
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
    start_resuming(session, key, torrent, folder, wanted, None);
    session.connect_peer(key, peer);
}

/// Starts `torrent` in `folder` as `key`, from its resume data when given, with no peer yet.
fn start_resuming(
    session: &Session,
    key: i64,
    torrent: &[u8],
    folder: &Path,
    wanted: &[bool],
    resume_data: Option<&[u8]>,
) {
    session
        .start(&Download {
            key,
            metadata: torrent,
            folder,
            wanted,
            trackers: &[],
            resume_data,
            upload_only: false,
            file_paths: &[],
        })
        .expect("the download starts");
}

/// What a download did for `seconds`: the phases it went through, each once in the order seen (checking by its stage
/// alone), its first status once it was no longer starting, and its last.
fn phases_for(session: &Session, key: i64, seconds: u64) -> (Vec<String>, Option<Status>, Status) {
    let mut seen: Vec<String> = Vec::new();
    let mut started_up = None;
    let started = Instant::now();
    loop {
        let now = status(session, key);
        let phase = match now.phase {
            Phase::Checking(_) => "Checking".to_owned(),
            other => format!("{other:?}"),
        };
        if seen.last() != Some(&phase) {
            seen.push(phase);
        }
        if now.phase != Phase::Starting && started_up.is_none() {
            started_up = Some(now.clone());
        }
        if started.elapsed() >= Duration::from_secs(seconds) {
            return (seen, started_up, now);
        }
        thread::sleep(Duration::from_millis(5));
    }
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
fn a_file_left_out_is_never_written_and_release_lets_go_of_the_others() {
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

    // Let go of, its files and the parts of the file left out can be deleted at once.
    session.release(3).expect("it lets go of its files");
    assert!(session.statuses().is_empty());
    assert_eq!(files_under(target.path()).len(), 3, "the two and the parts");
    fs::remove_dir_all(target.path().join("Overlap")).unwrap();
    for left in files_under(target.path()) {
        fs::remove_file(target.path().join(left)).unwrap();
    }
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
    // A whole piece, checked: `done` counts the parts of pieces under way too.
    wait_for("a piece is downloaded", Duration::from_secs(30), || {
        status(&session, 5).pieces.contains(&Piece::Had)
    });
    // Its pieces while it downloads: a piece each 64 KiB, some had, and none that no peer has, the seeder having
    // them all (libtorrent counts a seed in each piece's availability).
    let partway = status(&session, 5);
    assert_eq!(partway.phase, Phase::Downloading);
    assert_eq!(partway.pieces.len(), 96);
    let had = partway
        .pieces
        .iter()
        .filter(|piece| **piece == Piece::Had)
        .count();
    assert!((1..96).contains(&had), "{had} had");
    assert!(
        partway
            .pieces
            .iter()
            .all(|piece| matches!(piece, Piece::Had | Piece::Missing)),
        "{:?}",
        partway.pieces
    );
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
    assert!(paused.pieces.is_empty(), "only while it downloads");
    thread::sleep(Duration::from_secs(2));
    let later = status(&session, 5);
    assert_eq!(
        (later.done, later.downloaded),
        (paused.done, paused.downloaded),
        "nothing moves while paused"
    );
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
fn a_file_left_out_that_was_there_already_is_never_touched() {
    // Each piece overlaps the next file, so those left out share pieces with those wanted.
    let files = [
        ("09.bin", 20_000),
        ("10.bin", 20_000),
        ("11.bin", 20_000),
        ("12.bin", 20_000),
        ("13.bin", 20_000),
    ];
    let wanted = [false, false, true, true, false];
    for kind in [Kind::V1, Kind::Hybrid, Kind::V2] {
        let source = tempfile::tempdir().unwrap();
        let folder = folder_of(source.path(), "Show", &files);
        let torrent = make_torrent(&folder, kind, PIECE, false).unwrap();
        let (_seeding, peer) = seeder(&torrent, source.path(), None);

        // The person's own, which aren't the torrent's: other bytes under the same names.
        let target = tempfile::tempdir().unwrap();
        let show = target.path().join("Show");
        fs::create_dir_all(&show).unwrap();
        let mine = |name: &str| contents(u32::from(name.as_bytes()[1]) + 100, 20_000);
        for name in ["09.bin", "10.bin", "13.bin"] {
            fs::write(show.join(name), mine(name)).unwrap();
        }
        let untouched = |when: &str| {
            for name in ["09.bin", "10.bin", "13.bin"] {
                assert!(
                    fs::read(show.join(name)).unwrap() == mine(name),
                    "{name} changed {when}"
                );
            }
        };

        let session = local_session(None);
        start_downloading(&session, 7, &torrent, target.path(), &wanted, peer);
        wait_for("it's complete", Duration::from_secs(60), || {
            status(&session, 7).phase == Phase::Complete
        });
        untouched("while it downloaded");
        let resume = session.resume_data(&[7], false).remove(0).1;
        session.release(7).expect("it lets go of its files");
        untouched("once it left");

        // It seeds again from its resume data, and without it once its files are checked: the parts are beside them.
        for resume_data in [Some(resume.as_slice()), None] {
            let again = local_session(None);
            again
                .start(&Download {
                    key: 7,
                    metadata: &torrent,
                    folder: target.path(),
                    wanted: &wanted,
                    trackers: &[],
                    resume_data,
                    upload_only: true,
                    file_paths: &[],
                })
                .unwrap();
            wait_for("it's complete again", Duration::from_secs(30), || {
                status(&again, 7).phase == Phase::Complete
            });
            assert_eq!(status(&again, 7).files_changed, None);
            again.release(7).unwrap();
            untouched("while it seeded");
        }
    }
}

/// Big pieces of many blocks, so a download stopped part-way has pieces it was in the middle of.
const BIG_PIECE: u32 = 1024 * 1024;

#[test]
fn a_download_stopped_partway_goes_on_from_its_resume_data_without_a_check() {
    let size = 12 * 1024 * 1024;
    let source = tempfile::tempdir().unwrap();
    let folder = folder_of(source.path(), "Resumed", &[("big.bin", size)]);
    let torrent = make_torrent(&folder, Kind::Hybrid, BIG_PIECE, false).unwrap();
    // 2 MB a second: stopped after a few, it's in the middle of pieces.
    let (_seeding, peer) = seeder(&torrent, source.path(), Some(2 * 1024 * 1024));

    let target = tempfile::tempdir().unwrap();
    let first = local_session(None);
    start_downloading(&first, 4, &torrent, target.path(), &[true], peer);
    wait_for(
        "a third is downloaded, in the middle of a piece",
        Duration::from_secs(30),
        || {
            let done = status(&first, 4).done;
            done >= size as u64 / 3 && !done.is_multiple_of(u64::from(BIG_PIECE))
        },
    );
    first.pause(4);
    wait_for("it's paused", Duration::from_secs(10), || {
        status(&first, 4).phase == Phase::Paused
    });
    let stopped = status(&first, 4);
    let resume = first.resume_data(&[4], false);
    assert_eq!(resume.len(), 1, "it answers");
    assert_eq!(resume[0].0, 4);
    assert!(
        first.resume_data(&[4], true).is_empty(),
        "nothing changed since"
    );
    assert!(
        first.resume_data(&[99], false).is_empty(),
        "no such download"
    );
    first.close();
    println!(
        "stopped at {} of {}, {} downloaded, resume data {} bytes",
        stopped.done,
        stopped.wanted,
        stopped.downloaded,
        resume[0].1.len()
    );

    // The next start: nothing is checked, and it has all it had, the blocks of the pieces it was in the middle of
    // included (its resume data names the seeder, which it connects to again by itself).
    assert!(
        !stopped.done.is_multiple_of(u64::from(BIG_PIECE)),
        "stopped in the middle of a piece"
    );
    let second = local_session(None);
    start_resuming(
        &second,
        4,
        &torrent,
        target.path(),
        &[true],
        Some(&resume[0].1),
    );
    let (phases, started, _) = phases_for(&second, 4, 1);
    assert!(
        !phases.contains(&"Checking".to_owned()),
        "never checked: {phases:?}"
    );
    let started = started.expect("it started");
    assert_eq!(started.files_changed, None);
    assert_eq!(
        started.done, stopped.done,
        "everything it had: {phases:?} {started:?}"
    );
    wait_for("it's complete", Duration::from_secs(60), || {
        status(&second, 4).phase == Phase::Complete
    });
    let complete = status(&second, 4);
    println!(
        "then {} downloaded; {} in all of {}",
        complete.downloaded,
        stopped.downloaded + complete.downloaded,
        complete.wanted
    );
    // Nothing fetched twice: a block half received when it was stopped at most.
    assert!(
        stopped.downloaded + complete.downloaded <= complete.wanted + 16 * 1024,
        "{stopped:?} then {complete:?}"
    );
    assert_eq!(
        fs::read(target.path().join("Resumed").join("big.bin")).unwrap(),
        contents(1, size)
    );
}

#[test]
fn a_complete_torrent_starts_from_its_resume_data_without_a_check() {
    let source = tempfile::tempdir().unwrap();
    let album = folder_of(source.path(), "Album", &ALBUM);
    let torrent = make_torrent(&album, Kind::V1, PIECE, false).unwrap();
    let (seeding, _peer) = seeder(&torrent, source.path(), None);
    let resume = seeding.resume_data(&[1], false);
    seeding.close();

    let again = local_session(None);
    start_resuming(
        &again,
        1,
        &torrent,
        source.path(),
        &[true; 3],
        Some(&resume[0].1),
    );
    let (phases, _, now) = phases_for(&again, 1, 1);
    assert!(!phases.contains(&"Checking".to_owned()), "{phases:?}");
    assert_eq!(now.phase, Phase::Complete, "{phases:?}");
    assert_eq!((now.done, now.files_changed), (115_000, None));
}

#[test]
fn resume_data_is_refused_once_a_file_changed_and_its_files_are_checked_again() {
    let source = tempfile::tempdir().unwrap();
    let album = folder_of(source.path(), "Album", &ALBUM);
    let torrent = make_torrent(&album, Kind::Hybrid, PIECE, false).unwrap();
    let (seeding, _peer) = seeder(&torrent, source.path(), None);
    let resume = seeding.resume_data(&[1], false);
    seeding.close();

    // Another size: cut short.
    let theme = album.join("02 Theme.flac");
    fs::write(&theme, &contents(2, 70_000)[..30_000]).unwrap();
    let again = local_session(None);
    start_resuming(
        &again,
        1,
        &torrent,
        source.path(),
        &[true; 3],
        Some(&resume[0].1),
    );
    let (phases, _, now) = phases_for(&again, 1, 1);
    println!("{phases:?} {now:?}");
    let why = now
        .files_changed
        .clone()
        .expect("its resume data is refused");
    assert!(why.contains("02 Theme.flac"), "{why}");
    assert_eq!(now.phase, Phase::Downloading, "{phases:?}");
    // Checked again: what's left of its files is found, the rest is missing.
    assert!(now.done > 40_000 && now.done < now.wanted, "{now:?}");
    again.close();

    // Gone.
    fs::remove_file(&theme).unwrap();
    let gone = local_session(None);
    start_resuming(
        &gone,
        1,
        &torrent,
        source.path(),
        &[true; 3],
        Some(&resume[0].1),
    );
    let (phases, _, now) = phases_for(&gone, 1, 1);
    println!("{phases:?} {now:?}");
    assert!(now.files_changed.is_some(), "{now:?}");
    assert!(now.done > 40_000 && now.done < now.wanted, "{now:?}");
}

#[test]
fn a_paused_download_taken_out_starts_again_at_once_from_its_resume_data() {
    let size = 6 * 1024 * 1024;
    let source = tempfile::tempdir().unwrap();
    let folder = folder_of(source.path(), "Again", &[("big.bin", size)]);
    let torrent = make_torrent(&folder, Kind::V1, BIG_PIECE, false).unwrap();
    let (_seeding, peer) = seeder(&torrent, source.path(), Some(2 * 1024 * 1024));

    let target = tempfile::tempdir().unwrap();
    let session = local_session(None);
    start_downloading(&session, 6, &torrent, target.path(), &[true], peer);
    wait_for("a third is downloaded", Duration::from_secs(30), || {
        status(&session, 6).done >= size as u64 / 3
    });
    session.pause(6);
    let resume = session.resume_data(&[6], false);
    let stopped = status(&session, 6);
    // Taken out and started again in the same session, as Resume does, at once.
    session.remove(6);
    start_resuming(
        &session,
        6,
        &torrent,
        target.path(),
        &[true],
        Some(&resume[0].1),
    );
    let (phases, started, _) = phases_for(&session, 6, 1);
    assert!(!phases.contains(&"Checking".to_owned()), "{phases:?}");
    assert_eq!(
        started.expect("it started").done,
        stopped.done,
        "{phases:?}"
    );

    // Paused again, its file cut short meanwhile: started again, it's checked instead.
    session.pause(6);
    let resume = session.resume_data(&[6], false);
    session.remove(6);
    let file = target.path().join("Again").join("big.bin");
    fs::OpenOptions::new()
        .write(true)
        .open(&file)
        .unwrap()
        .set_len(1024 * 1024)
        .unwrap();
    start_resuming(
        &session,
        6,
        &torrent,
        target.path(),
        &[true],
        Some(&resume[0].1),
    );
    let (phases, _, now) = phases_for(&session, 6, 1);
    println!("{phases:?} {now:?}");
    assert!(now.files_changed.is_some(), "{now:?}");
    assert!(now.done <= 1024 * 1024, "what's left of it: {now:?}");
}

/// Starts `torrent` in `folder` to seed, uploading only, from its resume data when given.
fn start_seeding(
    session: &Session,
    key: i64,
    torrent: &[u8],
    folder: &Path,
    resume_data: Option<&[u8]>,
) {
    let wanted = vec![true; read_file(torrent).unwrap().files.len()];
    session
        .start(&Download {
            key,
            metadata: torrent,
            folder,
            wanted: &wanted,
            trackers: &[],
            resume_data,
            upload_only: true,
            file_paths: &[],
        })
        .expect("seeding starts");
}

/// The address a session listens on, on the loopback address.
fn address_of(session: &Session) -> SocketAddr {
    let port = wait_for_port(session, "it listens", Duration::from_secs(10));
    SocketAddr::from((Ipv4Addr::LOCALHOST, port))
}

#[test]
fn a_finished_torrent_seeds_again_from_its_resume_data_and_its_uploads_add_up() {
    let size = 3 * 1024 * 1024;
    let source = tempfile::tempdir().unwrap();
    let folder = folder_of(source.path(), "Shared", &[("big.bin", size)]);
    let torrent = make_torrent(&folder, Kind::Hybrid, 256 * 1024, false).unwrap();
    // Finished in a first session, as a download would: its resume data kept.
    let (first, _) = seeder(&torrent, source.path(), None);
    let resume = first.resume_data(&[1], false);
    first.close();

    // Seeding again in a new session, uploading only, without a check.
    let seeding = local_session(None);
    start_seeding(&seeding, 1, &torrent, source.path(), Some(&resume[0].1));
    let (phases, _, now) = phases_for(&seeding, 1, 1);
    assert!(!phases.contains(&"Checking".to_owned()), "{phases:?}");
    assert_eq!(now.phase, Phase::Complete);
    let peer = address_of(&seeding);

    let target = tempfile::tempdir().unwrap();
    let downloading = local_session(None);
    start_downloading(&downloading, 2, &torrent, target.path(), &[true], peer);
    wait_for("the downloader has it all", Duration::from_secs(60), || {
        status(&downloading, 2).phase == Phase::Complete
    });
    assert_eq!(
        fs::read(target.path().join("Shared").join("big.bin")).unwrap(),
        contents(1, size)
    );
    // libtorrent counts its uploads a moment later.
    wait_for("its uploads are counted", Duration::from_secs(10), || {
        status(&seeding, 1).uploaded >= size as u64
    });
    let seeded = status(&seeding, 1);
    let downloaded = status(&downloading, 2).downloaded;
    println!(
        "uploaded {} of {size}, downloaded {downloaded}",
        seeded.uploaded
    );
    assert!(
        seeded.uploaded >= downloaded && seeded.uploaded <= size as u64 + 64 * 1024,
        "{seeded:?}, {downloaded} downloaded"
    );
    assert_eq!(seeded.downloaded, 0, "a seed downloads nothing");
}

#[test]
fn a_seed_whose_file_went_missing_never_downloads_it() {
    let source = tempfile::tempdir().unwrap();
    let album = folder_of(source.path(), "Album", &ALBUM);
    let torrent = make_torrent(&album, Kind::V1, PIECE, false).unwrap();
    // A peer that has it all, connected to the seed.
    let (_other, peer) = seeder(&torrent, source.path(), None);

    let copy = tempfile::tempdir().unwrap();
    let copied = folder_of(copy.path(), "Album", &ALBUM);
    fs::remove_file(copied.join("02 Theme.flac")).unwrap();
    let seeding = local_session(None);
    start_seeding(&seeding, 1, &torrent, copy.path(), None);
    seeding.connect_peer(1, peer);
    let (phases, _, now) = phases_for(&seeding, 1, 3);
    println!("{phases:?} {now:?}");
    assert_eq!(now.phase, Phase::Downloading, "it lacks some: {phases:?}");
    assert!(now.done < now.wanted, "{now:?}");
    assert_eq!(now.downloaded, 0, "nothing fetched");
    assert!(!copied.join("02 Theme.flac").exists());
}

#[test]
fn the_upload_limit_changes_while_it_seeds() {
    let size = 4 * 1024 * 1024;
    let source = tempfile::tempdir().unwrap();
    let folder = folder_of(source.path(), "Limited", &[("big.bin", size)]);
    let torrent = make_torrent(&folder, Kind::V1, 256 * 1024, false).unwrap();
    let base = local_settings(None);
    let (seeding, peer) = seeder_with(&base, &torrent, source.path());
    // 256 KB a second from now on, for every download together.
    seeding.apply(&Settings {
        upload_limit: Some(256 * 1024),
        ..base.clone()
    });

    let target = tempfile::tempdir().unwrap();
    let downloading = local_session(None);
    start_downloading(&downloading, 2, &torrent, target.path(), &[true], peer);
    thread::sleep(Duration::from_secs(4));
    let limited = status(&downloading, 2);
    println!("after 4 s at 256 KB/s: {} of {size}", limited.done);
    assert!(
        limited.done < size as u64 / 2,
        "held to the limit: {limited:?}"
    );

    seeding.apply(&base);
    wait_for("the rest comes at once", Duration::from_secs(10), || {
        status(&downloading, 2).phase == Phase::Complete
    });
}

/// A port of the loopback address that nothing listens on now.
fn free_port() -> u16 {
    free_port_on(Ipv4Addr::LOCALHOST)
}

#[test]
fn a_new_port_moves_its_listener_while_two_sessions_talk() {
    let size = 2 * 1024 * 1024;
    let source = tempfile::tempdir().unwrap();
    let folder = folder_of(source.path(), "Moving", &[("big.bin", size)]);
    let torrent = make_torrent(&folder, Kind::V1, 64 * 1024, false).unwrap();
    let slow = Some(256 * 1024);
    let (seeding, old) = seeder(&torrent, source.path(), slow);
    let network = seeding.network();
    assert_eq!(network.listening, [old.port()], "{network:?}");
    assert_eq!(network.forwarding, Forwarding::NotAsked);

    let target = tempfile::tempdir().unwrap();
    let downloading = local_session(None);
    start_downloading(&downloading, 2, &torrent, target.path(), &[true], old);
    wait_for("some of it is downloaded", Duration::from_secs(30), || {
        status(&downloading, 2).done > 0
    });
    let network = seeding.network();
    assert!(
        !network.connected_in_v4 && !network.connected_in_v6,
        "a peer on the loopback address isn't from outside"
    );

    let port = free_port();
    let moved = local_settings_on(Ipv4Addr::LOCALHOST, port, slow);
    seeding.apply(&moved);
    wait_for_with(
        "it listens on the new port",
        Duration::from_secs(10),
        || seeding.network().listening == [port],
        || format!("{:?}", seeding.network()),
    );
    assert_eq!(seeding.listen_port(), Some(port));
    assert!(
        TcpStream::connect(old).is_err(),
        "nothing listens on the old port any more"
    );
    // Its connections went with the old port (a uTP one the other side only notices once it times out). Started again,
    // the download reaches it on the new port, and with the limit lifted it finishes; so does a new peer.
    let partway = status(&downloading, 2).done;
    downloading.remove(2);
    let new = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    start_downloading(&downloading, 2, &torrent, target.path(), &[true], new);
    let second_target = tempfile::tempdir().unwrap();
    let second = local_session(None);
    start_downloading(&second, 3, &torrent, second_target.path(), &[true], new);
    seeding.apply(&Settings {
        upload_limit: None,
        ..moved
    });
    assert_eq!(
        seeding.listen_port(),
        Some(port),
        "the same port, whatever else changed"
    );
    wait_for("both are complete", Duration::from_secs(30), || {
        status(&second, 3).phase == Phase::Complete
            && status(&downloading, 2).phase == Phase::Complete
    });
    println!("{partway} bytes before the port changed");
    for folder in [target.path(), second_target.path()] {
        assert_eq!(
            fs::read(folder.join("Moving").join("big.bin")).unwrap(),
            contents(1, size)
        );
    }
}

#[test]
fn listens_on_another_port_when_its_own_is_held() {
    // libtorrent holds its ports for itself alone (on Windows, a program that doesn't may have its port shared).
    let port = free_port_pair_on(Ipv4Addr::LOCALHOST);
    let holder =
        Session::new(&local_settings_on(Ipv4Addr::LOCALHOST, port, None)).expect("a session");
    assert_eq!(address_of(&holder).port(), port);
    let session = Session::new(&Settings {
        listen_interfaces: format!("127.0.0.1:{port}"),
        ..Settings::default()
    })
    .expect("a session");
    wait_for_with(
        "it listens",
        Duration::from_secs(10),
        || !session.network().listening.is_empty(),
        || format!("{:?}", session.network()),
    );
    let network = session.network();
    println!("{network:?}");
    assert!(!network.listening.contains(&port), "{network:?}");
    assert_ne!(session.listen_port(), Some(port));
}

#[test]
fn a_download_that_requires_encryption_takes_nothing_from_a_plain_peer() {
    let source = tempfile::tempdir().unwrap();
    let album = folder_of(source.path(), "Album", &ALBUM);
    let torrent = make_torrent(&album, Kind::V1, PIECE, false).unwrap();
    let plain = Settings {
        encryption: Encryption::Refused,
        ..loopback_settings(2, None)
    };
    let (_plain, plain_peer) = seeder_with(&plain, &torrent, source.path());

    let target = tempfile::tempdir().unwrap();
    let downloading = Session::new(&Settings {
        encryption: Encryption::Required,
        ..local_settings(None)
    })
    .expect("a session");
    start_downloading(
        &downloading,
        1,
        &torrent,
        target.path(),
        &[true; 3],
        plain_peer,
    );
    thread::sleep(Duration::from_secs(3));
    let refused = status(&downloading, 1);
    assert_eq!(
        (refused.done, refused.peers),
        (0, 0),
        "no plain connection: {refused:?}"
    );

    let (_allowing, allowing_peer) =
        seeder_with(&loopback_settings(3, None), &torrent, source.path());
    downloading.connect_peer(1, allowing_peer);
    wait_for(
        "it's all downloaded from the peer that allows encryption",
        Duration::from_secs(30),
        || status(&downloading, 1).phase == Phase::Complete,
    );
}

#[test]
fn the_download_limit_holds_and_lifts() {
    let size = 4 * 1024 * 1024;
    let source = tempfile::tempdir().unwrap();
    let folder = folder_of(source.path(), "Limited", &[("big.bin", size)]);
    let torrent = make_torrent(&folder, Kind::V1, 256 * 1024, false).unwrap();
    let (_seeding, peer) = seeder(&torrent, source.path(), None);

    // 256 KB a second, for every download together.
    let base = local_settings(None);
    let limited = Settings {
        download_limit: Some(256 * 1024),
        ..base.clone()
    };
    let target = tempfile::tempdir().unwrap();
    let downloading = Session::new(&limited).expect("a session");
    start_downloading(&downloading, 2, &torrent, target.path(), &[true], peer);
    thread::sleep(Duration::from_secs(4));
    let held = status(&downloading, 2);
    println!("after 4 s at 256 KB/s: {} of {size}", held.done);
    assert!(held.done > 0, "it downloads: {held:?}");
    assert!(held.done < size as u64 / 2, "held to the limit: {held:?}");

    downloading.apply(&base);
    wait_for("the rest comes at once", Duration::from_secs(10), || {
        status(&downloading, 2).phase == Phase::Complete
    });
}

#[test]
fn the_most_peers_per_torrent_holds_for_running_downloads_too() {
    let source = tempfile::tempdir().unwrap();
    let folder = folder_of(source.path(), "Shared", &[("big.bin", 4 * 1024 * 1024)]);
    let torrent = make_torrent(&folder, Kind::V1, 64 * 1024, false).unwrap();
    // Three seeders, each slow enough that the download takes a while, on addresses of their own.
    let seeders: Vec<(Session, SocketAddr)> = (2..=4)
        .map(|last| {
            seeder_with(
                &loopback_settings(last, Some(128 * 1024)),
                &torrent,
                source.path(),
            )
        })
        .collect();

    let base = local_settings(None);
    let two = Settings {
        peers_per_torrent: Some(2),
        ..base.clone()
    };
    let target = tempfile::tempdir().unwrap();
    let downloading = Session::new(&two).expect("a session");
    start_resuming(&downloading, 1, &torrent, target.path(), &[true], None);
    for (_, peer) in &seeders {
        downloading.connect_peer(1, *peer);
    }
    thread::sleep(Duration::from_secs(3));
    let connected = downloading.peers(1).len();
    println!("with at most 2: {connected} peers");
    assert!((1..=2).contains(&connected), "{connected} peers");
    for _ in 0..3 {
        thread::sleep(Duration::from_millis(500));
        assert!(downloading.peers(1).len() <= 2, "never more");
    }

    // Without a limit of its own, the running download takes all three.
    downloading.apply(&base);
    for (_, peer) in &seeders {
        downloading.connect_peer(1, *peer);
    }
    wait_for(
        "it's connected to all three",
        Duration::from_secs(20),
        || downloading.peers(1).len() == 3,
    );

    // And a limit set while it runs closes the connections past it.
    downloading.apply(&two);
    wait_for("it's down to two", Duration::from_secs(20), || {
        downloading.peers(1).len() <= 2
    });
}

/// What a SOCKS5 proxy written for the tests was asked: each request, as "CONNECT 127.0.0.2:6881" or "CONNECT
/// localhost:80" (a name it resolved itself), "UDP ASSOCIATE" (which it refuses) or "SIGN-IN user" (a sign-in it
/// took).
type Asked = Arc<Mutex<Vec<String>>>;

/// A SOCKS5 proxy on the loopback address (RFC 1928, and RFC 1929's sign-in when `sign_in` is given), relaying the
/// connections it's asked for and noting each request. Its address, and what it was asked.
fn socks5_proxy(sign_in: Option<(&'static str, &'static str)>) -> (SocketAddr, Asked) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let asked: Asked = Arc::default();
    let noted = Arc::clone(&asked);
    thread::spawn(move || {
        for client in listener.incoming().flatten() {
            let noted = Arc::clone(&noted);
            thread::spawn(move || {
                let _ = relay(client, sign_in, &noted);
            });
        }
    });
    (address, asked)
}

fn relay(
    mut client: TcpStream,
    sign_in: Option<(&str, &str)>,
    asked: &Mutex<Vec<String>>,
) -> io::Result<()> {
    let note = |what: String| asked.lock().unwrap().push(what);
    let mut greeting = [0u8; 2];
    client.read_exact(&mut greeting)?;
    let mut methods = vec![0u8; usize::from(greeting[1])];
    client.read_exact(&mut methods)?;
    match sign_in {
        None => client.write_all(&[5, 0])?,
        Some((user, password)) => {
            if !methods.contains(&2) {
                return client.write_all(&[5, 0xff]);
            }
            client.write_all(&[5, 2])?;
            let mut version_and_length = [0u8; 2];
            client.read_exact(&mut version_and_length)?;
            let mut given_user = vec![0u8; usize::from(version_and_length[1])];
            client.read_exact(&mut given_user)?;
            let mut length = [0u8; 1];
            client.read_exact(&mut length)?;
            let mut given_password = vec![0u8; usize::from(length[0])];
            client.read_exact(&mut given_password)?;
            if given_user != user.as_bytes() || given_password != password.as_bytes() {
                return client.write_all(&[1, 1]);
            }
            note(format!("SIGN-IN {user}"));
            client.write_all(&[1, 0])?;
        }
    }
    let mut request = [0u8; 4];
    client.read_exact(&mut request)?;
    let host = match request[3] {
        1 => {
            let mut octets = [0u8; 4];
            client.read_exact(&mut octets)?;
            Ipv4Addr::from(octets).to_string()
        }
        3 => {
            let mut length = [0u8; 1];
            client.read_exact(&mut length)?;
            let mut name = vec![0u8; usize::from(length[0])];
            client.read_exact(&mut name)?;
            String::from_utf8_lossy(&name).into_owned()
        }
        _ => {
            let mut octets = [0u8; 16];
            client.read_exact(&mut octets)?;
            format!("[{}]", std::net::Ipv6Addr::from(octets))
        }
    };
    let mut port = [0u8; 2];
    client.read_exact(&mut port)?;
    let port = u16::from_be_bytes(port);
    if request[1] != 1 {
        note("UDP ASSOCIATE".to_owned());
        // Command not supported.
        return client.write_all(&[5, 7, 0, 1, 0, 0, 0, 0, 0, 0]);
    }
    note(format!("CONNECT {host}:{port}"));
    let target = (host.trim_matches(['[', ']']), port)
        .to_socket_addrs()?
        .find(|address| address.is_ipv4())
        .ok_or_else(|| io::Error::other("no address"))?;
    let Ok(server) = TcpStream::connect_timeout(&target, Duration::from_secs(5)) else {
        // Connection refused.
        return client.write_all(&[5, 5, 0, 1, 0, 0, 0, 0, 0, 0]);
    };
    client.write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 0])?;
    let (mut client_in, mut server_out) = (client.try_clone()?, server.try_clone()?);
    let upward = thread::spawn(move || io::copy(&mut client_in, &mut server_out));
    let (mut server_in, mut client_out) = (server, client);
    let _ = io::copy(&mut server_in, &mut client_out);
    let _ = upward.join();
    Ok(())
}

/// A tracker that only listens, on another loopback address: what reached it directly, over TCP and UDP.
struct Listening {
    http: SocketAddr,
    udp: SocketAddr,
    reached: Arc<Mutex<Vec<String>>>,
}

fn listening_tracker() -> Listening {
    let reached: Arc<Mutex<Vec<String>>> = Arc::default();
    let tcp = TcpListener::bind((Ipv4Addr::new(127, 0, 0, 5), 0)).unwrap();
    let udp = UdpSocket::bind((Ipv4Addr::new(127, 0, 0, 5), 0)).unwrap();
    let (http, udp_address) = (tcp.local_addr().unwrap(), udp.local_addr().unwrap());
    let noted = Arc::clone(&reached);
    thread::spawn(move || {
        for connection in tcp.incoming().flatten() {
            noted
                .lock()
                .unwrap()
                .push(format!("TCP from {}", connection.peer_addr().unwrap()));
        }
    });
    let noted = Arc::clone(&reached);
    thread::spawn(move || {
        let mut buffer = [0u8; 2048];
        while let Ok((_, from)) = udp.recv_from(&mut buffer) {
            noted.lock().unwrap().push(format!("UDP from {from}"));
        }
    });
    Listening {
        http,
        udp: udp_address,
        reached,
    }
}

/// A tracker that refuses every torrent, and how many times it was asked. It asks for an announce every
/// 5 seconds, but libtorrent waits 5 minutes at least, and 30 when a refusal gives no interval.
fn refusing_tracker() -> (SocketAddr, Arc<Mutex<u32>>) {
    let asked: Arc<Mutex<u32>> = Arc::default();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let count = Arc::clone(&asked);
    thread::spawn(move || {
        for mut connection in listener.incoming().flatten() {
            let _ = connection.read(&mut [0u8; 4096]);
            *count.lock().unwrap() += 1;
            let body = "d14:failure reason12:unregistered8:intervali5e12:min intervali5ee";
            let _ = write!(
                connection,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (address, asked)
}

#[test]
#[ignore = "takes 5 minutes, the least libtorrent waits between two announces"]
fn a_tracker_that_refuses_is_asked_again_while_it_waits() {
    let source = tempfile::tempdir().unwrap();
    let folder = folder_of(source.path(), "Refused", &[("a.bin", 40_000)]);
    let torrent = make_torrent(&folder, Kind::V1, PIECE, false).unwrap();
    let target = tempfile::tempdir().unwrap();
    let (address, asked) = refusing_tracker();
    let session = local_session(None);
    start_with_trackers(
        &session,
        1,
        &torrent,
        target.path(),
        &[format!("http://{address}/announce")],
    );
    wait_for("a second announce", Duration::from_secs(400), || {
        *asked.lock().unwrap() >= 2
    });
    let status = status(&session, 1);
    assert!(
        matches!(&status.trackers[0].answer, TrackerAnswer::Refused(why) if why == "unregistered"),
        "{:?}",
        status.trackers
    );
    assert!(
        matches!(status.phase, Phase::Downloading),
        "{:?}",
        status.phase
    );
}

/// `local_settings` going through a proxy.
fn proxied(proxy: SocketAddr, sign_in: Option<(&str, &str)>) -> Settings {
    Settings {
        proxy: Some(Proxy {
            host: proxy.ip().to_string(),
            port: proxy.port(),
            user: sign_in.map(|(user, _)| user.to_owned()).unwrap_or_default(),
            password: sign_in
                .map(|(_, password)| password.to_owned())
                .unwrap_or_default(),
        }),
        ..local_settings(None)
    }
}

/// Starts `torrent` in `folder` as `key` with these trackers, and no peer yet.
fn start_with_trackers(
    session: &Session,
    key: i64,
    torrent: &[u8],
    folder: &Path,
    trackers: &[String],
) {
    let wanted = vec![true; read_file(torrent).unwrap().files.len()];
    session
        .start(&Download {
            key,
            metadata: torrent,
            folder,
            wanted: &wanted,
            trackers,
            resume_data: None,
            upload_only: false,
            file_paths: &[],
        })
        .expect("the download starts");
}

#[test]
fn peers_trackers_and_names_go_through_the_proxy() {
    let source = tempfile::tempdir().unwrap();
    let album = folder_of(source.path(), "Album", &ALBUM);
    let torrent = make_torrent(&album, Kind::V1, PIECE, false).unwrap();
    let (_seeding, peer) = seeder_with(&loopback_settings(2, None), &torrent, source.path());
    let tracker = listening_tracker();
    let (proxy, asked) = socks5_proxy(Some(("tsundoku", "s3cret")));

    let target = tempfile::tempdir().unwrap();
    let downloading =
        Session::new(&proxied(proxy, Some(("tsundoku", "s3cret")))).expect("a session");
    let trackers = [
        format!("http://localhost:{}/announce", tracker.http.port()),
        format!("udp://{}/announce", tracker.udp),
    ];
    start_with_trackers(&downloading, 1, &torrent, target.path(), &trackers);
    downloading.connect_peer(1, peer);
    wait_for(
        "it's downloaded through the proxy",
        Duration::from_secs(30),
        || status(&downloading, 1).phase == Phase::Complete,
    );
    thread::sleep(Duration::from_secs(2));
    let asked = asked.lock().unwrap().clone();
    println!(
        "the proxy was asked: {asked:?}; {:?}",
        downloading.network()
    );
    assert!(
        asked.contains(&format!("CONNECT {peer}")),
        "the peer: {asked:?}"
    );
    assert!(asked.contains(&"SIGN-IN tsundoku".to_owned()), "{asked:?}");
    assert!(
        asked.contains(&format!("CONNECT localhost:{}", tracker.http.port())),
        "the tracker, by its name for the proxy to resolve: {asked:?}"
    );
    let reached = tracker.reached.lock().unwrap().clone();
    assert!(
        reached
            .iter()
            .all(|what| what.contains("127.0.0.1:") && what.starts_with("TCP")),
        "only the proxy reached the tracker, nothing went around it: {reached:?}"
    );
    assert_eq!(
        downloading.network().listening,
        Vec::<u16>::new(),
        "it listens for nobody"
    );
}

#[test]
fn a_proxy_that_cant_be_reached_means_no_connection_at_all() {
    let source = tempfile::tempdir().unwrap();
    let album = folder_of(source.path(), "Album", &ALBUM);
    let torrent = make_torrent(&album, Kind::V1, PIECE, false).unwrap();
    let (seeding, peer) = seeder_with(&loopback_settings(2, None), &torrent, source.path());
    let tracker = listening_tracker();
    let dead = SocketAddr::from((Ipv4Addr::LOCALHOST, free_port()));

    let target = tempfile::tempdir().unwrap();
    let downloading = Session::new(&proxied(dead, None)).expect("a session");
    let trackers = [
        format!("http://{}/announce", tracker.http),
        format!("udp://{}/announce", tracker.udp),
    ];
    start_with_trackers(&downloading, 1, &torrent, target.path(), &trackers);
    downloading.connect_peer(1, peer);
    thread::sleep(Duration::from_secs(6));
    let now = status(&downloading, 1);
    println!("{now:?} {:?}", downloading.network());
    assert_eq!((now.done, now.peers), (0, 0), "{now:?}");
    assert!(seeding.peers(1).is_empty(), "the seeder was never reached");
    assert_eq!(
        tracker.reached.lock().unwrap().clone(),
        Vec::<String>::new(),
        "nor the tracker"
    );
    assert!(downloading.network().proxy_error.is_some(), "it says so");

    // The seeder could be reached directly all along.
    let direct = local_session(None);
    let direct_target = tempfile::tempdir().unwrap();
    start_downloading(&direct, 1, &torrent, direct_target.path(), &[true; 3], peer);
    wait_for("it's downloaded directly", Duration::from_secs(30), || {
        status(&direct, 1).phase == Phase::Complete
    });
}

#[test]
fn a_proxy_set_while_it_downloads_ends_its_direct_connections() {
    let size = 4 * 1024 * 1024;
    let source = tempfile::tempdir().unwrap();
    let folder = folder_of(source.path(), "Slow", &[("big.bin", size)]);
    let torrent = make_torrent(&folder, Kind::V1, 64 * 1024, false).unwrap();
    let (seeding, peer) = seeder_with(
        &loopback_settings(2, Some(256 * 1024)),
        &torrent,
        source.path(),
    );
    let target = tempfile::tempdir().unwrap();
    let base = local_settings(None);
    let downloading = Session::new(&base).expect("a session");
    start_downloading(&downloading, 1, &torrent, target.path(), &[true], peer);
    wait_for("some of it is downloaded", Duration::from_secs(30), || {
        status(&downloading, 1).done > 0
    });

    let before = status(&downloading, 1);
    let talking: Vec<String> = seeding
        .peers(1)
        .into_iter()
        .map(|peer| peer.address)
        .collect();
    let dead = SocketAddr::from((Ipv4Addr::LOCALHOST, free_port()));
    downloading.apply(&proxied(dead, None));
    wait_for(
        "its direct connection ended",
        Duration::from_secs(10),
        || downloading.peers(1).is_empty(),
    );
    thread::sleep(Duration::from_secs(1));
    let held = status(&downloading, 1).done;
    downloading.connect_peer(1, peer);
    thread::sleep(Duration::from_secs(3));
    let after = status(&downloading, 1);
    assert_eq!(
        (after.done, after.peers),
        (held, 0),
        "nothing more came, and nobody is connected (the dead proxy may still be tried)"
    );
    let seen: Vec<String> = seeding
        .peers(1)
        .into_iter()
        .map(|peer| peer.address)
        .collect();
    assert!(
        seen.iter().all(|address| talking.contains(address)),
        "the seeder sees no new connection, only one ending (uTP notices late): {seen:?}, before {talking:?}"
    );
    assert!(
        after.downloaded >= before.downloaded,
        "its counts go on: {before:?} {after:?}"
    );

    // Cleared, it goes on directly.
    downloading.apply(&base);
    wait_for_port(&downloading, "it listens again", Duration::from_secs(10));
    downloading.connect_peer(1, peer);
    wait_for("it goes on", Duration::from_secs(20), || {
        status(&downloading, 1).done > held
    });
}

#[test]
fn renaming_active_torrent_files_moves_them_and_keeps_resume_data() {
    let source = tempfile::tempdir().unwrap();
    let album = folder_of(source.path(), "Album", &ALBUM);
    let torrent = make_torrent(&album, Kind::V1, PIECE, false).unwrap();
    let original_files = read_file(&torrent).unwrap().files;
    let wanted = vec![true; original_files.len()];
    let (_seeding, peer) = seeder(&torrent, source.path(), None);

    let target = tempfile::tempdir().unwrap();
    let downloading = local_session(None);
    start_downloading(&downloading, 1, &torrent, target.path(), &wanted, peer);
    wait_for("torrent finishes", Duration::from_secs(30), || {
        status(&downloading, 1).phase == Phase::Complete
    });

    let renamed_paths: Vec<String> = original_files
        .iter()
        .map(|file| {
            let suffix = file
                .path
                .split_once('/')
                .map_or(file.path.as_str(), |(_, rest)| rest);
            format!("Renamed Album/{suffix}")
        })
        .collect();
    downloading
        .rename_files(1, &renamed_paths)
        .expect("live rename succeeds");
    let mut expected = renamed_paths.clone();
    expected.sort();
    assert_eq!(files_under(target.path()), expected);

    let resume = downloading.resume_data(&[1], false);
    assert_eq!(resume.len(), 1);
    let resume_bytes = &resume[0].1;
    downloading.remove(1);

    let resumed = local_session(None);
    resumed
        .start(&Download {
            key: 2,
            metadata: &torrent,
            folder: target.path(),
            wanted: &wanted,
            trackers: &[],
            resume_data: Some(resume_bytes),
            upload_only: false,
            file_paths: &renamed_paths,
        })
        .expect("resumes with renamed paths");
    wait_for("resumed torrent completes", Duration::from_secs(20), || {
        status(&resumed, 2).phase == Phase::Complete
    });
    assert!(
        status(&resumed, 2).files_changed.is_none(),
        "resume data matched renamed paths without recheck"
    );
    resumed.release(2).expect("it lets go of its files");
}
