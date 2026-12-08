//! Torrents, a prototype behind the `torrents` feature for now (see `examples/torrent_files.rs`): what a magnet link or
//! a .torrent file holds, read through librqbit (Apache-2.0). A .torrent file lists its files itself. A magnet link
//! names only the torrent's info hash (with maybe a name and trackers), so its files are known once a peer, found
//! through the DHT or the link's trackers, sends the torrent's metadata: `read_magnet` waits for that, and downloads
//! nothing else and uploads nothing.
//!
//! librqbit is async (Tokio) and the core isn't, so each read runs on a runtime of its own, ended once it's answered.

use std::borrow::Cow;
use std::path::Path;
use std::time::Duration;

use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, DhtSessionConfig, Magnet, Session,
    SessionOptions, ValidatedTorrentMetaV1Info,
};

/// How long a read's runtime is given to end its tasks once answered.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(2);

/// What a torrent holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentContents {
    /// The v1 info hash in lowercase hex: the torrent whatever link led to it, as its ID in the history would be.
    pub info_hash: String,
    /// The torrent's name, which a torrent of several files is downloaded into as a folder. The info hash when it has
    /// none.
    pub name: String,
    /// Its files in the torrent's order, without the padding files some torrents add between them.
    pub files: Vec<TorrentFile>,
    /// The files' sizes together.
    pub bytes: u64,
    /// A private torrent's tracker is the only way to its peers: the DHT and peer exchange must stay off for it.
    pub private: bool,
    /// The torrent's metadata as a .torrent file has it, kept so that downloading it never asks peers for it again.
    pub torrent: Vec<u8>,
}

/// One of a torrent's files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentFile {
    /// Where it goes in the download's folder, joined with "/" as a shared folder's files are (`SharedFile::path`):
    /// under the torrent's name for a torrent of several files.
    pub path: String,
    pub size: u64,
}

/// Why a torrent's files couldn't be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TorrentError {
    #[error("not a magnet link: {0}")]
    NotAMagnet(String),
    /// A magnet link with a v2 info hash only (`urn:btmh:`): librqbit downloads v1 and hybrid torrents.
    #[error("a v2-only torrent, which can't be read yet")]
    V2Only,
    #[error("not a .torrent file: {0}")]
    NotATorrentFile(String),
    #[error("no peer sent the torrent's files within {0} seconds")]
    NoMetadata(u64),
    #[error("the torrent engine failed: {0}")]
    Engine(String),
}

/// Whether `text` is a magnet link naming a torrent: `magnet:?` (in any case) with a v1 (`urn:btih:`) or v2
/// (`urn:btmh:`) info hash.
pub fn is_magnet(text: &str) -> bool {
    let text = text.trim();
    text.get(..8)
        .is_some_and(|start| start.eq_ignore_ascii_case("magnet:?"))
        && Magnet::parse(text).is_ok()
}

/// The name a magnet link gives its torrent (`dn`), to show while its files are read.
pub fn magnet_name(link: &str) -> Option<String> {
    Magnet::parse(link.trim())
        .ok()?
        .name
        .filter(|name| !name.trim().is_empty())
}

/// What a .torrent file holds, read from its bytes without the network.
pub fn contents_of_file(bytes: &[u8]) -> Result<TorrentContents, TorrentError> {
    let parsed = librqbit::torrent_from_bytes(bytes)
        .map_err(|error| TorrentError::NotATorrentFile(error.to_string()))?;
    let info_hash = parsed.info_hash.as_string();
    let info = parsed
        .info
        .data
        .validate()
        .map_err(|error| TorrentError::NotATorrentFile(error.to_string()))?;
    Ok(contents(info_hash, &info, bytes.to_vec()))
}

/// What a magnet link's torrent holds, asked of its peers: found through the DHT and the link's trackers, waiting at
/// most `wait` for one to send the metadata. `work_folder` is where librqbit would download to, which a read never
/// writes in.
pub fn read_magnet(
    link: &str,
    work_folder: &Path,
    wait: Duration,
) -> Result<TorrentContents, TorrentError> {
    if !is_magnet(link) {
        return Err(TorrentError::NotAMagnet(link.to_owned()));
    }
    if Magnet::parse(link.trim()).is_ok_and(|magnet| magnet.as_id20().is_none()) {
        return Err(TorrentError::V2Only);
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("torrent-read")
        .enable_all()
        .build()
        .map_err(|error| TorrentError::Engine(error.to_string()))?;
    let answer = runtime.block_on(ask_peers(link.trim(), work_folder, wait));
    // librqbit leaves tasks running (the DHT's, its listeners'): the runtime ends them rather than wait for them.
    runtime.shutdown_timeout(SHUTDOWN_WAIT);
    answer
}

async fn ask_peers(
    link: &str,
    work_folder: &Path,
    wait: Duration,
) -> Result<TorrentContents, TorrentError> {
    let options = SessionOptions {
        // The DHT's routing table and the session's torrents stay in memory: a read keeps nothing on disk.
        dht: Some(DhtSessionConfig {
            persistence: None,
            ..DhtSessionConfig::default()
        }),
        persistence: None,
        // No listening port: a read only asks, so nothing needs to reach it. Nor is it announced on the local network.
        listen: None,
        disable_local_service_discovery: true,
        ..SessionOptions::default()
    };
    let session = Session::new_with_opts(work_folder.to_path_buf(), options)
        .await
        .map_err(engine)?;
    let add = session.add_torrent(
        AddTorrent::from_url(link),
        Some(AddTorrentOptions {
            list_only: true,
            ..AddTorrentOptions::default()
        }),
    );
    let answer = match tokio::time::timeout(wait, add).await {
        Err(_) => Err(TorrentError::NoMetadata(wait.as_secs())),
        Ok(Err(error)) => Err(engine(error)),
        Ok(Ok(AddTorrentResponse::ListOnly(listed))) => Ok(contents(
            listed.info_hash.as_string(),
            &listed.info,
            listed.torrent_bytes.to_vec(),
        )),
        Ok(Ok(_)) => Err(TorrentError::Engine(
            "the torrent was added instead of read".to_owned(),
        )),
    };
    session.stop().await;
    answer
}

/// librqbit's error with its causes (anyhow's alternate form).
fn engine(error: impl std::fmt::Display) -> TorrentError {
    TorrentError::Engine(format!("{error:#}"))
}

fn contents<B: AsRef<[u8]>>(
    info_hash: String,
    info: &ValidatedTorrentMetaV1Info<B>,
    torrent: Vec<u8>,
) -> TorrentContents {
    let name = info
        .name()
        .map_or_else(|| info_hash.clone(), Cow::into_owned);
    let several = info.info().files.is_some();
    let files: Vec<TorrentFile> = info
        .iter_file_details()
        .filter(|file| !file.attrs().padding)
        .map(|file| {
            let path = file.filename.to_vec().join("/");
            TorrentFile {
                path: if several {
                    format!("{name}/{path}")
                } else {
                    path
                },
                size: file.len,
            }
        })
        .collect();
    TorrentContents {
        bytes: files.iter().map(|file| file.size).sum(),
        info_hash,
        name,
        files,
        private: info.info().private,
        torrent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A .torrent file of two files in a folder ("Holiday": "notes.txt", 5 bytes, and "photos/beach.jpg", 7 bytes),
    /// one piece of 16 KiB, its hash made up: reading the file list never checks pieces.
    fn two_files() -> Vec<u8> {
        let mut bytes = b"d8:announce30:udp://tracker.example.org:13374:infod5:filesl".to_vec();
        bytes.extend_from_slice(
            b"d6:lengthi5e4:pathl9:notes.txteed6:lengthi7e4:pathl6:photos9:beach.jpgee",
        );
        bytes.extend_from_slice(b"e4:name7:Holiday12:piece lengthi16384e6:pieces20:");
        bytes.extend_from_slice(&[7; 20]);
        bytes.extend_from_slice(b"ee");
        bytes
    }

    #[test]
    fn a_torrent_file_lists_its_files_under_its_name() {
        let bytes = two_files();
        let contents = contents_of_file(&bytes).expect("the file is a torrent");
        assert_eq!(contents.name, "Holiday");
        assert_eq!(contents.info_hash.len(), 40);
        assert_eq!(
            contents.files,
            [
                TorrentFile {
                    path: "Holiday/notes.txt".to_owned(),
                    size: 5,
                },
                TorrentFile {
                    path: "Holiday/photos/beach.jpg".to_owned(),
                    size: 7,
                },
            ]
        );
        assert_eq!(contents.bytes, 12);
        assert!(!contents.private);
        assert_eq!(contents.torrent, bytes, "the metadata is kept as it came");
    }

    #[test]
    fn a_torrent_of_one_file_is_that_file() {
        let mut bytes =
            b"d4:infod6:lengthi42e4:name8:song.mp312:piece lengthi16384e6:pieces20:".to_vec();
        bytes.extend_from_slice(&[1; 20]);
        bytes.extend_from_slice(b"7:privatei1eee");
        let contents = contents_of_file(&bytes).expect("the file is a torrent");
        assert_eq!(
            contents.files,
            [TorrentFile {
                path: "song.mp3".to_owned(),
                size: 42,
            }]
        );
        assert!(contents.private);
    }

    #[test]
    fn anything_else_isnt_a_torrent_file() {
        assert!(matches!(
            contents_of_file(b"<html>Not found</html>"),
            Err(TorrentError::NotATorrentFile(_))
        ));
    }

    #[test]
    fn magnet_links_are_told_apart() {
        let link = "magnet:?xt=urn:btih:dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c&dn=Big+Buck+Bunny";
        assert!(is_magnet(link));
        assert!(is_magnet(&link.replace("magnet:", "MAGNET:")));
        assert_eq!(magnet_name(link).as_deref(), Some("Big Buck Bunny"));
        assert!(!is_magnet("magnet:?dn=No+Hash"));
        assert!(
            !is_magnet("dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c"),
            "a bare info hash isn't taken"
        );
        assert!(!is_magnet(
            "https://example.com/?xt=urn:btih:dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c"
        ));
        let v2_only = "magnet:?xt=urn:btmh:1220caf1e1c30e81cb361b9ee167c4aa64228a7fa4fa9f6105232b28ad099f3a302e";
        assert!(is_magnet(v2_only));
        assert_eq!(
            read_magnet(v2_only, Path::new("."), Duration::from_secs(1)),
            Err(TorrentError::V2Only)
        );
        assert!(matches!(
            read_magnet(
                "https://example.com/file.torrent",
                Path::new("."),
                Duration::from_secs(1)
            ),
            Err(TorrentError::NotAMagnet(_))
        ));
    }
}
