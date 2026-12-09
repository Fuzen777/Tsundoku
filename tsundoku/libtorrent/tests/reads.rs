//! Reads .torrent files of each kind (v1, hybrid and v2-only) through the real bridge, made here by a small bencode
//! writer, and magnet links in a session that never reaches the network.

use std::time::{Duration, Instant};

use tsundoku_libtorrent::{File, ReadError, Session, Settings, read_file, version};

/// A value as bencode writes it.
enum Bencode {
    Int(u64),
    Bytes(Vec<u8>),
    List(Vec<Bencode>),
    Dict(Vec<(String, Bencode)>),
}

impl Bencode {
    fn text(text: &str) -> Self {
        Self::Bytes(text.as_bytes().to_vec())
    }

    fn dict(entries: Vec<(&str, Bencode)>) -> Self {
        Self::Dict(
            entries
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect(),
        )
    }

    fn write(&self, out: &mut Vec<u8>) {
        match self {
            Self::Int(value) => out.extend_from_slice(format!("i{value}e").as_bytes()),
            Self::Bytes(bytes) => {
                out.extend_from_slice(format!("{}:", bytes.len()).as_bytes());
                out.extend_from_slice(bytes);
            }
            Self::List(items) => {
                out.push(b'l');
                for item in items {
                    item.write(out);
                }
                out.push(b'e');
            }
            Self::Dict(entries) => {
                // Bencode's dictionaries keep their keys sorted, by their bytes.
                let mut sorted: Vec<&(String, Bencode)> = entries.iter().collect();
                sorted.sort_by(|first, second| first.0.as_bytes().cmp(second.0.as_bytes()));
                out.push(b'd');
                for (key, value) in sorted {
                    Self::text(key).write(out);
                    value.write(out);
                }
                out.push(b'e');
            }
        }
    }

    fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write(&mut out);
        out
    }
}

const PIECE: u64 = 16384;

/// A v1 file entry: its size and its path's parts.
fn v1_file(size: u64, path: &[&str]) -> Bencode {
    Bencode::dict(vec![
        ("length", Bencode::Int(size)),
        (
            "path",
            Bencode::List(path.iter().map(|part| Bencode::text(part)).collect()),
        ),
    ])
}

/// A v1 padding file (BEP 47) of `size` bytes, which hybrid torrents put after each file but the last.
fn pad_file(size: u64) -> Bencode {
    Bencode::dict(vec![
        ("attr", Bencode::text("p")),
        ("length", Bencode::Int(size)),
        (
            "path",
            Bencode::List(vec![
                Bencode::text(".pad"),
                Bencode::text(&size.to_string()),
            ]),
        ),
    ])
}

/// A v2 file tree of files smaller than a piece, by name: each with its size and a pieces root, which reading the
/// file list never checks against the files.
fn file_tree(files: &[(&str, u64)]) -> Bencode {
    Bencode::Dict(
        files
            .iter()
            .enumerate()
            .map(|(index, (name, size))| {
                (
                    (*name).to_owned(),
                    Bencode::dict(vec![(
                        "",
                        Bencode::dict(vec![
                            ("length", Bencode::Int(*size)),
                            ("pieces root", Bencode::Bytes(vec![index as u8 + 1; 32])),
                        ]),
                    )]),
                )
            })
            .collect(),
    )
}

/// A .torrent file of `info`, with a tracker.
fn torrent(info: Bencode) -> Vec<u8> {
    Bencode::dict(vec![
        (
            "announce",
            Bencode::text("udp://tracker.example.org:1337/announce"),
        ),
        ("info", info),
    ])
    .bytes()
}

/// A v1 torrent of three files in a folder, in two subfolders.
fn v1_course() -> Vec<u8> {
    let files = [
        (1000, vec!["Week 1", "intro.mp4"]),
        (200, vec!["Week 1", "slides.pdf"]),
        (3000, vec!["Week 2", "talk.mp4"]),
    ];
    let total: u64 = files.iter().map(|(size, _)| size).sum();
    torrent(Bencode::dict(vec![
        (
            "files",
            Bencode::List(
                files
                    .iter()
                    .map(|(size, path)| v1_file(*size, path))
                    .collect(),
            ),
        ),
        ("name", Bencode::text("Course")),
        ("piece length", Bencode::Int(PIECE)),
        (
            "pieces",
            Bencode::Bytes(vec![7; 20 * total.div_ceil(PIECE) as usize]),
        ),
    ]))
}

/// A hybrid torrent of two small files: v1's list with a padding file between them, and v2's tree.
fn hybrid() -> Vec<u8> {
    torrent(Bencode::dict(vec![
        (
            "files",
            Bencode::List(vec![
                v1_file(5, &["a.txt"]),
                pad_file(PIECE - 5),
                v1_file(7, &["b.txt"]),
            ]),
        ),
        ("file tree", file_tree(&[("a.txt", 5), ("b.txt", 7)])),
        ("meta version", Bencode::Int(2)),
        ("name", Bencode::text("Hybrid")),
        ("piece length", Bencode::Int(PIECE)),
        ("pieces", Bencode::Bytes(vec![3; 40])),
    ]))
}

/// A v2-only torrent of two small files.
fn v2_only() -> Vec<u8> {
    torrent(Bencode::dict(vec![
        (
            "file tree",
            file_tree(&[("one.flac", 900), ("two.flac", 1200)]),
        ),
        ("meta version", Bencode::Int(2)),
        ("name", Bencode::text("Album")),
        ("piece length", Bencode::Int(PIECE)),
    ]))
}

fn files(list: &[(&str, u64)]) -> Vec<File> {
    list.iter()
        .map(|(path, size)| File {
            path: (*path).to_owned(),
            size: *size,
        })
        .collect()
}

fn is_hex(text: &str, length: usize) -> bool {
    text.len() == length
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

#[test]
fn says_which_libtorrent_it_is() {
    assert!(version().starts_with("2.1."), "{}", version());
}

#[test]
fn reads_a_v1_torrent_of_several_files() {
    let bytes = v1_course();
    let contents = read_file(&bytes).expect("a torrent");
    assert!(is_hex(contents.v1.as_deref().unwrap(), 40));
    assert_eq!(contents.v2, None);
    assert_eq!(contents.name, "Course");
    assert_eq!(
        contents.files,
        files(&[
            ("Course/Week 1/intro.mp4", 1000),
            ("Course/Week 1/slides.pdf", 200),
            ("Course/Week 2/talk.mp4", 3000)
        ])
    );
    assert!(!contents.private);
    assert_eq!(contents.torrent, bytes, "kept as it came");
}

#[test]
fn reads_a_hybrid_torrent_with_both_hashes_and_no_padding() {
    let contents = read_file(&hybrid()).expect("a torrent");
    assert!(is_hex(contents.v1.as_deref().unwrap(), 40));
    assert!(is_hex(contents.v2.as_deref().unwrap(), 64));
    assert_eq!(
        contents.files,
        files(&[("Hybrid/a.txt", 5), ("Hybrid/b.txt", 7)])
    );
}

#[test]
fn reads_a_v2_only_torrent() {
    let contents = read_file(&v2_only()).expect("a torrent");
    assert_eq!(contents.v1, None);
    assert!(is_hex(contents.v2.as_deref().unwrap(), 64));
    assert_eq!(
        contents.files,
        files(&[("Album/one.flac", 900), ("Album/two.flac", 1200)])
    );
}

#[test]
fn reads_a_private_torrent_of_one_file() {
    let bytes = torrent(Bencode::dict(vec![
        ("length", Bencode::Int(42)),
        ("name", Bencode::text("song.mp3")),
        ("piece length", Bencode::Int(PIECE)),
        ("pieces", Bencode::Bytes(vec![1; 20])),
        ("private", Bencode::Int(1)),
    ]));
    let contents = read_file(&bytes).expect("a torrent");
    assert_eq!(contents.files, files(&[("song.mp3", 42)]));
    assert!(contents.private);
}

#[test]
fn anything_else_isnt_a_torrent_file() {
    assert!(matches!(
        read_file(b"<html>Not found</html>"),
        Err(ReadError::NotATorrentFile(_))
    ));
}

#[test]
fn reads_a_torrent_files_trackers() {
    let contents = read_file(&v1_course()).expect("a torrent");
    assert_eq!(
        contents.trackers,
        ["udp://tracker.example.org:1337/announce"]
    );
}

#[test]
fn a_magnet_read_asks_nobody_when_stopped_or_refused() {
    // A session on this PC only, so nothing reaches the network.
    let session = Session::new(&Settings {
        listen_interfaces: "127.0.0.1:0".to_owned(),
        port_forwarding: false,
        dht: false,
        local_discovery: false,
        download_limit: None,
        upload_limit: None,
        require_encryption: false,
        limit_local_peers: false,
    })
    .expect("a session");
    let started = Instant::now();
    assert_eq!(
        session.read_magnet(
            "magnet:?xt=urn:btih:e4f19cf636409b72571766c2ae89c98fc21a109d",
            Duration::from_secs(60),
            || true
        ),
        Err(ReadError::Stopped)
    );
    assert!(matches!(
        session.read_magnet("magnet:?dn=No+Hash", Duration::from_secs(60), || false),
        Err(ReadError::NotAMagnet(_))
    ));
    assert_eq!(
        session.read_magnet(
            "magnet:?xt=urn:btih:e4f19cf636409b72571766c2ae89c98fc21a109d",
            Duration::from_secs(1),
            || false
        ),
        Err(ReadError::NoPeers),
        "nobody to ask"
    );
    assert!(started.elapsed() < Duration::from_secs(5));
}
