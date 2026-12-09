//! The seam between Tsundoku and the torrent engine: what the torrent list asks of an engine, in the core's own types.
//! The app answers it with libtorrent, through the `tsundoku-libtorrent` crate, the only one that names libtorrent, so
//! the core builds and tests without a C++ toolchain; tests answer it with a fake. Another engine replaces that crate
//! alone.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::cancel::CancelToken;

/// What reads a torrent's files: from a .torrent file's bytes, or from a magnet link's peers.
pub trait TorrentEngine: Send + Sync {
    /// What a .torrent file holds, read from its bytes without the network.
    fn read_file(&self, bytes: &[u8]) -> Result<TorrentContents, TorrentError>;

    /// What a magnet link's torrent holds, asked of its peers (found through the DHT and the link's trackers): only
    /// its file list, with no listening port, nothing uploaded and nothing kept on disk. Gives up with `NoPeers` once
    /// `wait` is over, and with `Cancelled` as soon as `cancel` is.
    fn read_magnet(
        &self,
        link: &str,
        wait: Duration,
        cancel: &CancelToken,
    ) -> Result<TorrentContents, TorrentError>;
}

/// What a torrent holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentContents {
    /// The v1 info hash (SHA-1) in lowercase hex, for a v1 or a hybrid torrent.
    pub v1: Option<String>,
    /// The v2 info hash (SHA-256) in lowercase hex, for a v2 or a hybrid torrent.
    pub v2: Option<String>,
    /// The torrent's name, which a torrent of several files is downloaded into as a folder. The info hash when it has
    /// none.
    pub name: String,
    /// Its files in the torrent's order, without the padding files some torrents add between them.
    pub files: Vec<TorrentFile>,
    /// A private torrent's tracker is the only way to its peers: the DHT and peer exchange must stay off for it.
    pub private: bool,
    /// The torrent's metadata as a .torrent file has it, kept so that downloading it never asks peers for it again.
    pub torrent: Vec<u8>,
}

impl TorrentContents {
    /// The hash that tells the torrent apart, whatever link led to it, and its ID in the history: the v1 one when it
    /// has one, else the v2 one.
    pub fn id(&self) -> &str {
        self.v1
            .as_deref()
            .or(self.v2.as_deref())
            .unwrap_or_default()
    }

    /// The files' sizes together.
    pub fn bytes(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }
}

/// One of a torrent's files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentFile {
    /// Where it goes in the download's folder, joined with "/" as a shared folder's files are (`SharedFile::path`):
    /// under the torrent's name for a torrent of several files.
    pub path: String,
    pub size: u64,
}

/// Why a torrent's files couldn't be read: the reason a torrent needs attention.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum TorrentError {
    /// No peer sent the torrent's file list in time. Trying again may find some.
    #[error("no peer sent the torrent's files within {seconds} seconds")]
    NoPeers {
        #[ts(type = "number")]
        seconds: u64,
    },
    /// A file dropped as a .torrent file that isn't one.
    #[error("not a .torrent file: {detail}")]
    NotATorrentFile { detail: String },
    /// Text that isn't a magnet link naming a torrent.
    #[error("not a magnet link: {link}")]
    NotAMagnet { link: String },
    /// The engine itself failed.
    #[error("the torrent engine failed: {detail}")]
    Engine { detail: String },
    /// The read was stopped: the torrent was removed, or the app is closing.
    #[error("stopped")]
    Cancelled,
}

impl TorrentError {
    /// Whether reading it again may work: not for what the torrent itself is.
    pub fn can_try_again(&self) -> bool {
        matches!(self, Self::NoPeers { .. } | Self::Engine { .. })
    }
}
