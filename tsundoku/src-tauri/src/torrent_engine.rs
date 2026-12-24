//! The torrent engine the app gives the core's torrent list: libtorrent, through the `tsundoku-libtorrent` crate,
//! adapted to `TorrentEngine` here so that neither the core nor the bridge knows the other. One session for the app,
//! started the first time a torrent is read or downloaded and ended when the app quits (`shut_down`).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tsundoku_core::cancel::CancelToken;
use tsundoku_core::torrents::{
    EngineNetwork, EnginePhase, EnginePiece, EngineSettings, EngineStatus, ListenFailure,
    PeerStatus, PortForwarding, PortMapper, TorrentContents, TorrentEngine, TorrentError,
    TorrentFile, TorrentJob, TrackerAnswer, TrackerStatus,
};
use tsundoku_libtorrent::{
    Contents, Download, Encryption, Forwarding, Phase, Piece, Proxy, ReadError, Session, Settings,
    Status, Tracker,
};

/// libtorrent, its session started when it's first needed.
#[derive(Default)]
pub struct Libtorrent {
    state: Mutex<EngineState>,
}

#[derive(Default)]
struct EngineState {
    /// What the session starts with, from the core.
    settings: Option<EngineSettings>,
    session: Option<Arc<Session>>,
    /// The app is closing: no session starts again.
    closed: bool,
}

impl Libtorrent {
    fn lock(&self) -> MutexGuard<'_, EngineState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The session, started now if it isn't yet.
    fn session(&self) -> Result<Arc<Session>, TorrentError> {
        let mut state = self.lock();
        if state.closed {
            return Err(TorrentError::Engine {
                detail: "the app is closing".to_owned(),
            });
        }
        if let Some(session) = &state.session {
            return Ok(Arc::clone(session));
        }
        // The core configures it before its first use; until then, libtorrent's own on a port the system picks.
        let settings = state
            .settings
            .as_ref()
            .map(session_settings)
            .unwrap_or_default();
        let session =
            Arc::new(Session::new(&settings).map_err(|detail| TorrentError::Engine { detail })?);
        state.session = Some(Arc::clone(&session));
        Ok(session)
    }

    /// The session if it's running: what doesn't need one never starts it.
    fn running(&self) -> Option<Arc<Session>> {
        self.lock().session.clone()
    }
}

impl TorrentEngine for Libtorrent {
    fn configure(&self, settings: &EngineSettings) {
        let session = {
            let mut state = self.lock();
            state.settings = Some(settings.clone());
            state.session.clone()
        };
        if let Some(session) = session {
            session.apply(&session_settings(settings));
        }
    }

    fn network(&self) -> Option<EngineNetwork> {
        let network = self.running()?.network();
        let mapper = |by| match by {
            tsundoku_libtorrent::PortMapper::Upnp => PortMapper::Upnp,
            tsundoku_libtorrent::PortMapper::NatPmp => PortMapper::NatPmp,
        };
        Some(EngineNetwork {
            listening: network.listening,
            failures: network
                .failures
                .into_iter()
                .map(|failure| ListenFailure {
                    port: failure.port,
                    taken: failure.taken,
                    error: failure.error,
                })
                .collect(),
            forwarding: match network.forwarding {
                Forwarding::NotAsked => PortForwarding::Off,
                Forwarding::NoAnswer => PortForwarding::NoAnswer,
                Forwarding::Forwarded { port, by } => PortForwarding::Forwarded {
                    port,
                    by: mapper(by),
                },
                Forwarding::Failed { error, by } => PortForwarding::Failed {
                    error,
                    by: mapper(by),
                },
            },
            connected_in_v4: network.connected_in_v4,
            connected_in_v6: network.connected_in_v6,
            proxy_error: network.proxy_error,
        })
    }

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
        self.session()?
            .read_magnet(link, wait, || cancel.is_cancelled())
            .map(contents)
            .map_err(|error| problem(error, wait))
    }

    fn start(&self, job: &TorrentJob) -> Result<(), TorrentError> {
        self.session()?
            .start(&Download {
                key: job.id,
                metadata: &job.metadata,
                folder: &job.folder,
                wanted: &job.wanted,
                trackers: &job.trackers,
                resume_data: job.resume_data.as_deref(),
                upload_only: job.upload_only,
                file_paths: &job.file_paths,
            })
            .map_err(|detail| TorrentError::Download { detail })
    }

    fn pause(&self, id: i64) {
        if let Some(session) = self.running() {
            session.pause(id);
        }
    }

    fn remove(&self, id: i64, delete_files: bool) -> Result<(), TorrentError> {
        let Some(session) = self.running() else {
            return Ok(());
        };
        session
            .remove(id, delete_files)
            .map_err(|detail| TorrentError::FilesNotDeleted { detail })
    }

    fn delete_files(&self, job: &TorrentJob) -> Result<(), TorrentError> {
        self.session()?
            .delete_files(&job.metadata, &job.folder, &job.file_paths)
            .map_err(|detail| TorrentError::FilesNotDeleted { detail })
    }

    fn rename_files(&self, id: i64, file_paths: &[String]) -> Result<(), TorrentError> {
        self.session()?
            .rename_files(id, file_paths)
            .map_err(|detail| TorrentError::RenameFailed { detail })
    }

    fn statuses(&self) -> Vec<EngineStatus> {
        self.running()
            .map(|session| session.statuses().into_iter().map(status).collect())
            .unwrap_or_default()
    }

    fn file_progress(&self, id: i64) -> Option<Vec<u64>> {
        self.running()?.file_progress(id)
    }

    fn peers(&self, id: i64) -> Vec<PeerStatus> {
        self.running()
            .map(|session| {
                session
                    .peers(id)
                    .into_iter()
                    .map(|peer| PeerStatus {
                        address: peer.address,
                        client: peer.client,
                        download_speed: peer.download_rate,
                        upload_speed: peer.upload_rate,
                        progress: peer.progress,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn resume_data(&self, ids: &[i64], changed_only: bool) -> Vec<(i64, Vec<u8>)> {
        self.running()
            .map(|session| session.resume_data(ids, changed_only))
            .unwrap_or_default()
    }

    fn shut_down(&self) {
        let session = {
            let mut state = self.lock();
            state.closed = true;
            state.session.take()
        };
        // Outside the lock: ending the session waits a moment for the trackers to be told.
        if let Some(session) = session {
            session.close();
        }
    }
}

/// The core's settings as the bridge's session takes them: listening on every address, IPv4 and IPv6, and leaving
/// peers on the home network out of the speed limits, as libtorrent does.
fn session_settings(settings: &EngineSettings) -> Settings {
    Settings {
        listen_interfaces: Settings::listening_on(settings.port),
        port_forwarding: settings.port_forwarding,
        dht: settings.dht,
        local_discovery: settings.local_discovery,
        download_limit: settings.download_limit,
        upload_limit: settings.upload_limit,
        peers_per_torrent: settings.peers_per_torrent,
        proxy: settings.proxy.as_ref().map(|proxy| Proxy {
            host: proxy.host.clone(),
            port: proxy.port,
            user: proxy.user.clone(),
            password: proxy
                .password
                .as_ref()
                .map(|password| password.reveal().to_owned())
                .unwrap_or_default(),
        }),
        encryption: if settings.require_encryption {
            Encryption::Required
        } else {
            Encryption::Allowed
        },
        limit_local_peers: false,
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
        trackers: read.trackers,
        torrent: read.torrent,
    }
}

fn problem(error: ReadError, wait: Duration) -> TorrentError {
    match error {
        ReadError::NotATorrentFile(detail) => TorrentError::NotATorrentFile { detail },
        ReadError::NotAMagnet(link) => TorrentError::NotAMagnet { link },
        ReadError::NoPeers => TorrentError::NoPeers {
            seconds: wait.as_secs(),
            // The core knows whether the DHT was on.
            without_dht: false,
        },
        ReadError::Stopped => TorrentError::Cancelled,
        ReadError::Engine(detail) => TorrentError::Engine { detail },
    }
}

fn status(status: Status) -> EngineStatus {
    EngineStatus {
        id: status.key,
        phase: match status.phase {
            Phase::Starting => EnginePhase::Starting,
            Phase::Checking(fraction) => EnginePhase::Checking { fraction },
            Phase::Downloading => EnginePhase::Downloading,
            Phase::Complete => EnginePhase::Complete,
            Phase::Paused => EnginePhase::Paused,
        },
        done: status.done,
        wanted: status.wanted,
        download_speed: status.download_rate,
        upload_speed: status.upload_rate,
        wire_download_speed: status.wire_download_rate,
        wire_upload_speed: status.wire_upload_rate,
        downloaded: status.downloaded,
        uploaded: status.uploaded,
        peers: status.peers,
        seeds: status.seeds,
        trackers: status.trackers.into_iter().map(tracker).collect(),
        error: status.error,
        files_changed: status.files_changed,
        pieces: status
            .pieces
            .into_iter()
            .map(|piece| match piece {
                Piece::NotWanted => EnginePiece::NotWanted,
                Piece::Had => EnginePiece::Had,
                Piece::Missing => EnginePiece::Missing,
                Piece::Unavailable => EnginePiece::Unavailable,
            })
            .collect(),
    }
}

fn tracker(tracker: Tracker) -> TrackerStatus {
    TrackerStatus {
        url: tracker.url,
        answer: match tracker.answer {
            tsundoku_libtorrent::TrackerAnswer::NotYet => TrackerAnswer::NotYet,
            tsundoku_libtorrent::TrackerAnswer::Working(peers) => TrackerAnswer::Working { peers },
            tsundoku_libtorrent::TrackerAnswer::Refused(message) => {
                TrackerAnswer::Refused { message }
            }
            tsundoku_libtorrent::TrackerAnswer::Unreachable(message) => {
                TrackerAnswer::Unreachable { message }
            }
        },
    }
}
