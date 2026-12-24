//! The seam between Tsundoku and the torrent engine: what the torrent list asks of an engine, in the core's own types.
//! The app answers it with libtorrent, through the `tsundoku-libtorrent` crate, the only one that names libtorrent, so
//! the core builds and tests without a C++ toolchain; tests answer it with a fake. Another engine replaces that crate
//! alone.
//!
//! The engine runs one session for the app, which reads and downloads share: it starts at the first read or the first
//! download and stays until `shut_down`, so someone who never adds a torrent has no port open and no DHT traffic.

use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::network::EngineNetwork;
use crate::cancel::CancelToken;
use crate::passwords::Password;
use crate::settings::TorrentSettings;

/// What reads a torrent's files, from a .torrent file's bytes or from a magnet link's peers, and downloads them.
pub trait TorrentEngine: Send + Sync {
    /// The settings its session runs with: given before the first read or download, and again whenever Settings →
    /// Torrents changes, applied at once to a session running, its downloads going on.
    fn configure(&self, settings: &EngineSettings);

    /// What the session knows of its network: where it listens, what the router said of forwarding the port, whether a
    /// peer from outside connected in. `None` while no session runs.
    fn network(&self) -> Option<EngineNetwork>;

    /// What a .torrent file holds, read from its bytes without the network.
    fn read_file(&self, bytes: &[u8]) -> Result<TorrentContents, TorrentError>;

    /// What a magnet link's torrent holds, asked of its peers (found through the DHT and the link's trackers): only
    /// its file list, with nothing uploaded and nothing kept on disk. Gives up with `NoPeers` once `wait` is over, and
    /// with `Cancelled` as soon as `cancel` is.
    fn read_magnet(
        &self,
        link: &str,
        wait: Duration,
        cancel: &CancelToken,
    ) -> Result<TorrentContents, TorrentError>;

    /// Starts downloading a torrent from its kept metadata, straight into its folder, taking only the files wanted, and
    /// from its resume data when it has some: then it goes on from where it was without checking its files, unless they
    /// changed since (`EngineStatus::files_changed`). It runs until paused or removed; the core follows it through
    /// `statuses`.
    fn start(&self, job: &TorrentJob) -> Result<(), TorrentError>;

    /// Pauses a torrent the engine has: nothing moves, and its data and its place in the session are kept. It goes on
    /// only once taken out (`remove`) and started again from its resume data.
    fn pause(&self, id: i64);

    /// Takes a torrent out of the engine, with `delete_files` deleting what it downloaded, and returning only once
    /// that's done. Without it, its files stay as they are.
    fn remove(&self, id: i64, delete_files: bool) -> Result<(), TorrentError>;

    /// Deletes what a torrent the engine doesn't have downloaded into its folder (stopped before a restart, say):
    /// its files and anything the engine kept beside them, nothing else.
    fn delete_files(&self, job: &TorrentJob) -> Result<(), TorrentError>;

    /// Renames files of a torrent active in the engine (paths in non-pad order).
    fn rename_files(&self, _id: i64, _file_paths: &[String]) -> Result<(), TorrentError> {
        Ok(())
    }

    /// Every torrent the engine has, as it is now.
    fn statuses(&self) -> Vec<EngineStatus>;

    /// How many bytes of each of a torrent's files are downloaded and checked, in its order (`TorrentContents::files`),
    /// counting whole pieces only. `None` for a torrent the engine doesn't have.
    fn file_progress(&self, id: i64) -> Option<Vec<u64>>;

    /// The peers a torrent is connected to now; none for one the engine hasn't.
    fn peers(&self, id: i64) -> Vec<PeerStatus>;

    /// Each torrent's resume data, as bytes the core keeps for `TorrentJob::resume_data`: which pieces it has, and the
    /// blocks of those it's in the middle of, written to its files first. Waits for the answers, a few seconds at most.
    /// With `changed_only`, a torrent that hasn't changed since its last gives none, as does one the engine hasn't.
    fn resume_data(&self, ids: &[i64], changed_only: bool) -> Vec<(i64, Vec<u8>)>;

    /// Ends the session, telling the trackers: the app is closing. Nothing is read or downloaded after it.
    fn shut_down(&self);
}

/// What the engine's session runs with: Settings → Torrents as saved (`of`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineSettings {
    /// The port peers reach it on, picked the first time the engine is used and kept in settings.json.
    pub port: u16,
    /// Asks the router to forward the port (UPnP and NAT-PMP).
    pub port_forwarding: bool,
    /// Finds peers through the DHT; a private torrent never does, whatever this says.
    pub dht: bool,
    /// Finds peers on the local network.
    pub local_discovery: bool,
    /// In bytes a second; `None` for no limit.
    pub download_limit: Option<u64>,
    pub upload_limit: Option<u64>,
    /// The most peers each torrent connects to; `None` for the engine's own. A torrent running takes a change too.
    pub peers_per_torrent: Option<u32>,
    /// Takes only encrypted connections. Off: encryption is offered and accepted, never required.
    pub require_encryption: bool,
    /// A SOCKS5 proxy peers, trackers and their names all go through, never around it. While one is set, the port
    /// isn't listened on or forwarded, and the DHT and local discovery are off (`of` sees to it).
    pub proxy: Option<EngineProxy>,
}

/// A SOCKS5 proxy, with its password (its `Debug` hides it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineProxy {
    pub host: String,
    pub port: u16,
    /// Empty for none.
    pub user: String,
    pub password: Option<Password>,
}

impl EngineSettings {
    /// Settings → Torrents as saved, on the port kept, with the proxy's password kept apart. How many download at once
    /// is the core's own. A proxy turns port forwarding, the DHT and local discovery off, which nothing could reach
    /// through it, or which would go around it; cleared, they're as saved again.
    pub fn of(settings: &TorrentSettings, port: u16, proxy_password: Option<Password>) -> Self {
        let proxied = settings.proxy.is_some();
        Self {
            port,
            port_forwarding: settings.port_forwarding && !proxied,
            dht: settings.dht && !proxied,
            local_discovery: settings.local_discovery && !proxied,
            download_limit: settings.download_limit,
            upload_limit: settings.upload_limit,
            peers_per_torrent: settings.peers_per_torrent,
            require_encryption: settings.require_encryption,
            proxy: settings.proxy.as_ref().map(|proxy| EngineProxy {
                host: proxy.host.clone(),
                port: proxy.port,
                user: proxy.user.clone(),
                password: proxy_password.filter(|_| !proxy.user.is_empty()),
            }),
        }
    }
}

/// A torrent to download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentJob {
    /// The torrent's ID in the list, which the engine knows it by.
    pub id: i64,
    /// Its metadata as kept (`TorrentContents::torrent`).
    pub metadata: Vec<u8>,
    /// Where it downloads: its files go straight there, a torrent of several files in a folder of its name.
    pub folder: PathBuf,
    /// Which of its files to take, in its order (`TorrentContents::files`).
    pub wanted: Vec<bool>,
    /// Its trackers, besides those its metadata names: a magnet link's.
    pub trackers: Vec<String>,
    /// What the engine said of it when it last ran (`TorrentEngine::resume_data`), kept beside its metadata.
    pub resume_data: Option<Vec<u8>>,
    /// To seed only: it uploads and never downloads, so one whose files went missing meanwhile is checked and says so
    /// rather than download them again.
    pub upload_only: bool,
    /// Custom relative paths in the torrent's non-pad file order; empty to use metadata defaults.
    pub file_paths: Vec<String>,
}

/// A torrent the engine has, as it is now.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineStatus {
    pub id: i64,
    pub phase: EnginePhase,
    /// Bytes of the files wanted that are downloaded and checked, and their size.
    pub done: u64,
    pub wanted: u64,
    /// In bytes a second, the files' data only.
    pub download_speed: u64,
    pub upload_speed: u64,
    /// In bytes a second, everything sent and received for it (the peer protocol and trackers too), as a network
    /// monitor counts it: what the title bar's speeds add up.
    pub wire_download_speed: u64,
    pub wire_upload_speed: u64,
    /// The files' data downloaded and uploaded since it was started, in bytes.
    pub downloaded: u64,
    pub uploaded: u64,
    /// The peers connected, and how many of them have the whole torrent.
    pub peers: u32,
    pub seeds: u32,
    /// Each of its trackers with its last answer.
    pub trackers: Vec<TrackerStatus>,
    /// Why it stopped, in the engine's words: a file it couldn't write, say.
    pub error: Option<String>,
    /// Why the resume data it was started from didn't fit its files any more, in the engine's words (a file gone, or of
    /// another size): it checks them all again instead.
    pub files_changed: Option<String>,
    /// While it downloads, each of its pieces in order (`downloading::piece_map` draws them); empty otherwise.
    pub pieces: Vec<EnginePiece>,
}

/// One of a downloading torrent's pieces, as the engine says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnginePiece {
    /// Only in files left out.
    NotWanted,
    Had,
    Missing,
    /// Missing, and no peer connected has it: only said while some are connected.
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EnginePhase {
    /// Just handed over: the engine looks whether its resume data still fits its files, a moment. What it has isn't
    /// known yet.
    Starting,
    /// Its files on disk are checked against the torrent, `fraction` of them so far.
    Checking {
        fraction: f32,
    },
    Downloading,
    /// Every file wanted is downloaded and checked.
    Complete,
    Paused,
}

/// One of a torrent's trackers, with its last answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TrackerStatus {
    pub url: String,
    pub answer: TrackerAnswer,
}

/// A peer a torrent is connected to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PeerStatus {
    /// "ip:port", or "[ip]:port" for IPv6.
    pub address: String,
    /// The program it says it is, in its own words.
    pub client: String,
    /// In bytes a second, the files' data only.
    #[ts(type = "number")]
    pub download_speed: u64,
    #[ts(type = "number")]
    pub upload_speed: u64,
    /// How much of the torrent it has, from 0 to 1.
    pub progress: f32,
}

/// A tracker's last answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum TrackerAnswer {
    /// Not asked yet, or no answer yet.
    NotYet,
    /// It answered, with this many peers.
    Working { peers: u32 },
    /// It answered that it won't have the torrent, in its own words ("unregistered torrent").
    Refused { message: String },
    /// It couldn't be reached, or answered with an error: why, in the engine's words.
    Unreachable { message: String },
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
    /// The trackers it names: a .torrent file's, a magnet link's.
    pub trackers: Vec<String>,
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

/// Why a torrent needs attention: its files couldn't be read, or its download stopped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum TorrentError {
    /// No peer sent the torrent's file list in time. Trying again may find some.
    #[error("no peer sent the torrent's files within {seconds} seconds")]
    NoPeers {
        #[ts(type = "number")]
        seconds: u64,
        /// The DHT was off (Settings → Torrents), so only its trackers and peers on the home network were asked.
        #[serde(default)]
        without_dht: bool,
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
    /// Its trackers won't have it, and nothing came from anywhere else for a while: the tracker's own words.
    #[error("the tracker {tracker} refused it: {message}")]
    TrackerRefused { tracker: String, message: String },
    /// Its download stopped on an error, or couldn't start, in the engine's words: a file it couldn't write, say.
    #[error("the download stopped: {detail}")]
    Download { detail: String },
    /// Remove with its files couldn't delete some of them: a file open in another app, say.
    #[error("couldn't delete its files: {detail}")]
    FilesNotDeleted { detail: String },
    /// Its files went missing or changed since they were complete (Files Missing): moved or deleted while it was
    /// finished, or found so by the engine while it seeded or before it seeded again. Which, or what the engine found.
    /// Locate Files… takes the folder they're in now.
    #[error("its files are missing or changed: {detail}")]
    FilesMissing {
        detail: String,
        /// It was seeding: once its files are found, it seeds again.
        #[serde(default)]
        seeding: bool,
    },
    /// Some of what it downloaded went missing from `folder` before it was complete: moved or deleted. Try Again
    /// downloads it again; Locate Files… takes the folder it's in now.
    #[error("some of what it downloaded is no longer in {folder}: {detail}")]
    FilesGone { folder: String, detail: String },
    /// Open File or Show in Folder found none of its files where they should be, though they can't be said to be gone:
    /// a drive that can't be told about, or a removed seeding archive's file asked for while what it unpacked is still
    /// there. Where they were.
    #[error("its files aren't there anymore: {path}")]
    FilesNotThere { path: String },
    /// Open File or Show in Folder found its files gone, so it just left Torrents for History (as the minute's look
    /// would have it): the row is gone, and the action has nothing more to say.
    #[error("its files are gone, so it left Torrents for History")]
    LeftForHistory,
    /// Locate Files… didn't find its files in `folder`: none of them, or for a torrent whose files were complete, not
    /// all of them at their size. Which.
    #[error("its files aren't in {folder}: {detail}")]
    NotLocated { folder: String, detail: String },
    /// Moving its files would replace a file of the same name in the folder they go to: nothing moved.
    #[error("{path} is there already, so nothing moved")]
    NameTaken { path: String },
    /// A file or folder name is invalid on Windows.
    #[error("{detail}")]
    InvalidName { detail: String },
    /// Renaming the torrent's file or folder failed.
    #[error("couldn't rename: {detail}")]
    RenameFailed { detail: String },
    /// The folder picked for its files is inside its own folder, which moves.
    #[error("{folder} is inside its own folder")]
    InsideItself { folder: String },
    /// Its files are complete, but couldn't all move from the folder they downloaded into apart to its own `folder`: a
    /// file another app holds, a drive without room. Those that moved stay there.
    #[error("its files couldn't move to {folder}: {detail}")]
    MoveFailed { folder: String, detail: String },
}

impl TorrentError {
    /// Whether trying again may work: not for what the torrent itself is.
    pub fn can_try_again(&self) -> bool {
        matches!(
            self,
            Self::NoPeers { .. }
                | Self::Engine { .. }
                | Self::TrackerRefused { .. }
                | Self::Download { .. }
                | Self::FilesMissing { .. }
                | Self::FilesGone { .. }
                | Self::MoveFailed { .. }
        )
    }
}
