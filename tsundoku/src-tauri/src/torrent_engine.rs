//! The torrent engine the app gives the core's torrent list: libtorrent, through the `tsundoku-libtorrent` crate,
//! adapted to `TorrentEngine` here so that neither the core nor the bridge knows the other.

use std::time::Duration;

use tsundoku_core::cancel::CancelToken;
use tsundoku_core::torrents::{TorrentContents, TorrentEngine, TorrentError, TorrentFile};
use tsundoku_libtorrent::{Contents, ReadError};

/// Reads torrents with libtorrent.
pub struct Libtorrent;

impl TorrentEngine for Libtorrent {
    fn read_file(&self, bytes: &[u8]) -> Result<TorrentContents, TorrentError> {
        tsundoku_libtorrent::read_file(bytes)
            .map(contents)
            .map_err(|error| problem(error, Duration::ZERO))
    }

    fn read_magnet(
        &self,
        link: &str,
        wait: Duration,
        cancel: &CancelToken,
    ) -> Result<TorrentContents, TorrentError> {
        tsundoku_libtorrent::read_magnet(link, wait, || cancel.is_cancelled())
            .map(contents)
            .map_err(|error| problem(error, wait))
    }
}

fn contents(read: Contents) -> TorrentContents {
    TorrentContents {
        v1: read.v1,
        v2: read.v2,
        name: read.name,
        files: read
            .files
            .into_iter()
            .map(|file| TorrentFile {
                path: file.path,
                size: file.size,
            })
            .collect(),
        private: read.private,
        torrent: read.torrent,
    }
}

fn problem(error: ReadError, wait: Duration) -> TorrentError {
    match error {
        ReadError::NotATorrentFile(detail) => TorrentError::NotATorrentFile { detail },
        ReadError::NotAMagnet(link) => TorrentError::NotAMagnet { link },
        ReadError::NoPeers => TorrentError::NoPeers {
            seconds: wait.as_secs(),
        },
        ReadError::Stopped => TorrentError::Cancelled,
        ReadError::Engine(detail) => TorrentError::Engine { detail },
    }
}
