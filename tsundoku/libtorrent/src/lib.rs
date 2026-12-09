//! What a .torrent file or a magnet link holds, read through libtorrent 2.1 over a cxx bridge (src/shim.cc): its v1 and
//! v2 hashes, name, files and metadata. A .torrent file is read without the network. A magnet link's file list is asked
//! of its peers, found through the DHT and the link's trackers: the torrent is added so that nothing of its files is
//! downloaded and nothing is uploaded, and removed once a peer sent its metadata. Reads at once share one libtorrent
//! session, started by the first and ended after the last, which keeps nothing on disk: while nothing is read, no
//! socket is open and no engine thread runs.

use std::thread;
use std::time::{Duration, Instant};

#[cxx::bridge(namespace = "tsundoku_libtorrent")]
mod ffi {
    struct TorrentFile {
        path: String,
        size: u64,
    }

    /// A torrent's contents, or why they couldn't be read (`ok` false).
    struct Contents {
        ok: bool,
        error: String,
        /// The v1 (SHA-1) and v2 (SHA-256) info hashes in lowercase hex, empty for one it hasn't.
        v1: String,
        v2: String,
        name: String,
        files: Vec<TorrentFile>,
        private_torrent: bool,
        /// A .torrent file of the metadata a magnet link's peers sent (empty for a .torrent file, kept as it came).
        torrent: Vec<u8>,
    }

    struct Started {
        ok: bool,
        /// Not a magnet link libtorrent reads, else the engine failed.
        not_a_magnet: bool,
        error: String,
        id: u64,
    }

    struct Polled {
        done: bool,
        contents: Contents,
    }

    unsafe extern "C++" {
        include!("tsundoku-libtorrent/src/shim.h");

        fn version() -> String;
        fn read_torrent_file(bytes: &[u8]) -> Contents;
        fn start_read(link: &str, work_folder: &str) -> Started;
        fn poll_read(id: u64) -> Polled;
        fn end_read(id: u64);
    }
}

/// How often a magnet link's read looks whether its metadata came, it was stopped, or its time is up.
const LOOK_EVERY: Duration = Duration::from_millis(250);

/// What a torrent holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contents {
    /// The v1 info hash (SHA-1) in lowercase hex, for a v1 or a hybrid torrent.
    pub v1: Option<String>,
    /// The v2 info hash (SHA-256) in lowercase hex, for a v2 or a hybrid torrent.
    pub v2: Option<String>,
    pub name: String,
    /// Its files in the torrent's order, paths joined with "/" (under the torrent's name for several files), without
    /// the padding files v1 and hybrid torrents may have between them.
    pub files: Vec<File>,
    pub private: bool,
    /// The torrent as a .torrent file: the bytes read, or one made of the metadata a magnet link's peers sent.
    pub torrent: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub path: String,
    pub size: u64,
}

/// Why a torrent couldn't be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    NotATorrentFile(String),
    NotAMagnet(String),
    /// No peer sent the metadata in the time given.
    NoPeers,
    /// The read was stopped by the caller.
    Stopped,
    Engine(String),
}

/// libtorrent's version, as it names itself ("2.1.3.0").
pub fn version() -> String {
    ffi::version()
}

/// What a .torrent file holds, read from its bytes without the network.
pub fn read_file(bytes: &[u8]) -> Result<Contents, ReadError> {
    let read = ffi::read_torrent_file(bytes);
    if !read.ok {
        return Err(ReadError::NotATorrentFile(read.error));
    }
    let mut contents = contents_of(read);
    contents.torrent = bytes.to_vec();
    Ok(contents)
}

/// What a magnet link's torrent holds, asked of its peers, waiting at most `wait` for one to send the metadata, and
/// giving up as soon as `stopped` says so.
pub fn read_magnet(
    link: &str,
    wait: Duration,
    stopped: impl Fn() -> bool,
) -> Result<Contents, ReadError> {
    if stopped() {
        return Err(ReadError::Stopped);
    }
    // Where libtorrent would save the torrent's files: a read takes none of them, so it never writes there.
    let work_folder = std::env::temp_dir();
    let started = ffi::start_read(link.trim(), &work_folder.to_string_lossy());
    if !started.ok {
        return Err(if started.not_a_magnet {
            ReadError::NotAMagnet(started.error)
        } else {
            ReadError::Engine(started.error)
        });
    }
    let _ending = EndRead(started.id);
    let deadline = Instant::now() + wait;
    loop {
        let polled = ffi::poll_read(started.id);
        if polled.done {
            return if polled.contents.ok {
                Ok(contents_of(polled.contents))
            } else {
                Err(ReadError::Engine(polled.contents.error))
            };
        }
        if stopped() {
            return Err(ReadError::Stopped);
        }
        if Instant::now() >= deadline {
            return Err(ReadError::NoPeers);
        }
        thread::sleep(LOOK_EVERY);
    }
}

/// Ends a read however it ended: its torrent leaves the session, and the session ends with the last read.
struct EndRead(u64);

impl Drop for EndRead {
    fn drop(&mut self) {
        ffi::end_read(self.0);
    }
}

fn contents_of(read: ffi::Contents) -> Contents {
    let hash = |hash: String| Some(hash).filter(|hash| !hash.is_empty());
    Contents {
        v1: hash(read.v1),
        v2: hash(read.v2),
        name: read.name,
        files: read
            .files
            .into_iter()
            .map(|file| File {
                path: file.path,
                size: file.size,
            })
            .collect(),
        private: read.private_torrent,
        torrent: read.torrent,
    }
}
