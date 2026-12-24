//! Torrents through libtorrent 2.1 over a cxx bridge (src/shim.cc): what a .torrent file or a magnet link holds, and
//! downloading. A .torrent file is read without the network. Everything else goes through a `Session`, which reads and
//! downloads share: a magnet link's file list is asked of its peers, found through the DHT and the link's trackers, so
//! that nothing of its files is downloaded and nothing is uploaded, and a download writes straight into its folder,
//! taking only the files wanted. It knows nothing of Tsundoku: its downloads are known by the caller's keys.

use std::net::SocketAddr;
use std::path::Path;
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
        trackers: Vec<String>,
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

    struct SessionSettings {
        /// libtorrent's `listen_interfaces`: "0.0.0.0:6881,[::]:6881".
        listen_interfaces: String,
        port_forwarding: bool,
        dht: bool,
        local_discovery: bool,
        /// In bytes a second, 0 for none.
        download_limit: u64,
        upload_limit: u64,
        /// 0 allowed, 1 required, 2 refused (`Encryption`).
        encryption: u8,
        /// The most peers each download connects to, 0 for libtorrent's own (no limit but the session's).
        peers_per_torrent: u32,
        /// A SOCKS5 proxy everything goes through, an empty host for none; an empty user name for none.
        proxy_host: String,
        proxy_port: u16,
        proxy_user: String,
        proxy_password: String,
        limit_local_peers: bool,
    }

    /// Listening on a port failed.
    struct ListenFailure {
        port: u16,
        /// Another program holds it.
        taken: bool,
        error: String,
    }

    /// What the session knows of its network since its listening settings last changed.
    struct NetworkState {
        running: bool,
        /// The ports it listens on for peers (TCP), each once.
        listening: Vec<u16>,
        failures: Vec<ListenFailure>,
        /// 0 not asked, 1 asked and no answer yet, 2 forwarded, 3 failed.
        forwarding: u8,
        forwarded_port: u16,
        /// The router answered through UPnP, else NAT-PMP.
        by_upnp: bool,
        forwarding_error: String,
        /// A peer from outside the home network connected in over TCP, by IPv4 or IPv6.
        connected_in_v4: bool,
        connected_in_v6: bool,
        /// The latest error with the proxy since it was set, empty for none.
        proxy_error: String,
    }

    struct DownloadParams {
        key: i64,
        metadata: Vec<u8>,
        save_path: String,
        /// One for each file that isn't padding, in the torrent's order.
        wanted: Vec<bool>,
        trackers: Vec<String>,
        /// Its resume data from an earlier run, empty for none.
        resume_data: Vec<u8>,
        /// Uploads only, never downloads (libtorrent's upload mode).
        upload_only: bool,
        /// Custom relative paths per non-pad file, empty to use metadata/resume defaults.
        file_paths: Vec<String>,
    }

    struct TrackerState {
        url: String,
        /// 0 no answer yet, 1 working, 2 refused, 3 unreachable.
        answer: u8,
        message: String,
        peers: u32,
    }

    struct DownloadStatus {
        key: i64,
        /// 0 checking, 1 downloading, 2 complete, 3 paused, 4 starting (its resume data checked against its files).
        phase: u8,
        checked: f32,
        done: u64,
        wanted: u64,
        download_rate: u64,
        upload_rate: u64,
        /// Everything sent and received for it, the peer protocol and trackers included, in bytes a second.
        wire_download_rate: u64,
        wire_upload_rate: u64,
        downloaded: u64,
        uploaded: u64,
        peers: u32,
        seeds: u32,
        error: String,
        trackers: Vec<TrackerState>,
        /// Why the resume data it was started from was refused, empty when it wasn't.
        files_changed: String,
        /// While it downloads, each piece: 0 not wanted, 1 had, 2 missing, 3 missing and no peer connected has it
        /// (only with peers connected). Empty otherwise.
        pieces: Vec<u8>,
    }

    struct FileProgress {
        found: bool,
        bytes: Vec<u64>,
    }

    struct PeerState {
        /// "ip:port", or "[ip]:port" for IPv6.
        address: String,
        client: String,
        download_rate: u64,
        upload_rate: u64,
        /// How much of the torrent it has, from 0 to 1.
        progress: f32,
    }

    struct Made {
        ok: bool,
        error: String,
        torrent: Vec<u8>,
    }

    struct ResumeData {
        key: i64,
        bytes: Vec<u8>,
    }

    unsafe extern "C++" {
        include!("tsundoku-libtorrent/src/shim.h");

        type Session;

        fn version() -> String;
        fn read_torrent_file(bytes: &[u8]) -> Contents;
        fn make_torrent(folder: &str, kind: u8, piece_size: u32, private_torrent: bool) -> Made;
        fn new_session(settings: &SessionSettings) -> UniquePtr<Session>;

        fn start_read(self: &Session, link: &str, work_folder: &str) -> Started;
        fn poll_read(self: &Session, id: u64) -> Polled;
        fn end_read(self: &Session, id: u64);
        fn start_download(self: &Session, params: &DownloadParams) -> String;
        fn pause_download(self: &Session, key: i64);
        fn resume_download(self: &Session, key: i64);
        fn remove_download(self: &Session, key: i64, delete_files: bool) -> String;
        fn rename_download_files(self: &Session, key: i64, file_paths: &[String]) -> String;
        fn delete_download_files(
            self: &Session,
            metadata: &[u8],
            save_path: &str,
            file_paths: &[String],
        ) -> String;
        fn download_statuses(self: &Session) -> Vec<DownloadStatus>;
        fn file_progress(self: &Session, key: i64) -> FileProgress;
        fn download_peers(self: &Session, key: i64) -> Vec<PeerState>;
        fn save_resume_data(self: &Session, keys: &[i64], changed_only: bool) -> Vec<ResumeData>;
        fn apply_settings(self: &Session, settings: &SessionSettings);
        fn network(self: &Session) -> NetworkState;
        fn listen_port(self: &Session) -> u16;
        fn connect_peer(self: &Session, key: i64, address: &str, port: u16);
        fn close(self: &Session);
    }
}

// SAFETY: every method of the C++ session takes its own lock (shim.cc), so it's used from any thread at once.
unsafe impl Send for ffi::Session {}
// SAFETY: as above.
unsafe impl Sync for ffi::Session {}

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
    /// The trackers it names: a .torrent file's, a magnet link's.
    pub trackers: Vec<String>,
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

/// What a session runs with. Everything but `limit_local_peers` can change while it runs (`Session::apply`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// A SOCKS5 proxy everything goes through: peers, trackers and the names they're reached by. While one is set the
    /// session listens for nobody, asks no router to forward a port, and the DHT and local discovery are off; a proxy
    /// that can't be reached means no peers at all, never a connection around it.
    pub proxy: Option<Proxy>,
    /// Where it listens, as libtorrent's `listen_interfaces` takes it: "0.0.0.0:6881,[::]:6881".
    pub listen_interfaces: String,
    /// UPnP and NAT-PMP.
    pub port_forwarding: bool,
    pub dht: bool,
    pub local_discovery: bool,
    /// In bytes a second, `None` for no limit.
    pub download_limit: Option<u64>,
    pub upload_limit: Option<u64>,
    pub encryption: Encryption,
    /// The most peers each download connects to, 2 at least; `None` for libtorrent's own: no limit of each download's,
    /// only the session's (`connections_limit`, 200).
    pub peers_per_torrent: Option<u32>,
    /// Whether the speed limits hold for peers on the local network too. libtorrent leaves them out, and so does the
    /// app; tests on the loopback address need them in. Only when the session starts.
    pub limit_local_peers: bool,
}

impl Settings {
    /// Listening on every address on `port`, IPv4 and IPv6.
    pub fn listening_on(port: u16) -> String {
        format!("0.0.0.0:{port},[::]:{port}")
    }
}

impl Default for Settings {
    /// Listening on a port the system picks, every address, and nothing else: no port forwarding, DHT or local
    /// discovery, no limits, encryption allowed.
    fn default() -> Self {
        Self {
            listen_interfaces: Self::listening_on(0),
            port_forwarding: false,
            dht: false,
            local_discovery: false,
            download_limit: None,
            upload_limit: None,
            encryption: Encryption::Allowed,
            peers_per_torrent: None,
            proxy: None,
            limit_local_peers: false,
        }
    }
}

/// A SOCKS5 proxy. Its `Debug` hides the password.
#[derive(Clone, PartialEq, Eq)]
pub struct Proxy {
    pub host: String,
    pub port: u16,
    /// Empty for none: the proxy is then asked for no sign-in.
    pub user: String,
    pub password: String,
}

impl std::fmt::Debug for Proxy {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Proxy")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("user", &self.user)
            .field("password", &"<password>")
            .finish()
    }
}

/// Protocol encryption, for connections both ways.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encryption {
    /// Offered and accepted, never required: a peer that doesn't encrypt connects in plain.
    Allowed,
    /// Only encrypted connections, their whole stream (RC4): fewer peers.
    Required,
    /// Only plain connections. For tests.
    Refused,
}

/// What a session knows of its network: where it listens, what the router said, whether a peer connected in. Since its
/// listening settings last changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    /// The ports it listens on for peers, each once: the one asked for, or one the system picked when that was taken.
    pub listening: Vec<u16>,
    /// Ports it couldn't listen on.
    pub failures: Vec<ListenFailure>,
    pub forwarding: Forwarding,
    /// A peer from outside the home network (not the loopback address, a private, link-local or shared range) has
    /// connected in over TCP, by IPv4 or by IPv6. Over uTP proves nothing: it may come through the hole the session's
    /// own UDP traffic punched in the router.
    pub connected_in_v4: bool,
    pub connected_in_v6: bool,
    /// The latest error with the proxy since it was set, in libtorrent's words: it couldn't be reached, say.
    pub proxy_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListenFailure {
    pub port: u16,
    /// Another program holds it.
    pub taken: bool,
    /// Why, in the system's words.
    pub error: String,
}

/// What the router said of forwarding the port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Forwarding {
    /// Port forwarding is off.
    NotAsked,
    /// Asked, and no router answered yet: there may be none that takes such requests.
    NoAnswer,
    /// A router forwards this port of its own to the session's.
    Forwarded { port: u16, by: PortMapper },
    /// A router answered, and didn't forward it.
    Failed { error: String, by: PortMapper },
}

/// How a router was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortMapper {
    Upnp,
    NatPmp,
}

/// A torrent to download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download<'a> {
    /// What the caller knows it by.
    pub key: i64,
    /// Its .torrent file, or the metadata a magnet link's peers sent (`Contents::torrent`).
    pub metadata: &'a [u8],
    pub folder: &'a Path,
    /// Which of its files to take, in its order (`Contents::files`).
    pub wanted: &'a [bool],
    /// Trackers besides those its metadata names.
    pub trackers: &'a [String],
    /// Its resume data from an earlier run (`Session::resume_data`): it goes on from there without checking its files,
    /// unless they changed since (`Status::files_changed`).
    pub resume_data: Option<&'a [u8]>,
    /// To seed: it uploads what it has and never downloads, so pieces found missing when its files are checked stay
    /// missing (`Status::done` below `wanted`) rather than being fetched.
    pub upload_only: bool,
    /// Custom relative paths per non-pad file, empty to use the torrent's own names.
    pub file_paths: &'a [String],
}

/// A download, as it is now.
#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub key: i64,
    pub phase: Phase,
    /// Bytes of the files wanted that are downloaded and checked, and their size.
    pub done: u64,
    pub wanted: u64,
    /// In bytes a second, the files' data only.
    pub download_rate: u64,
    pub upload_rate: u64,
    /// In bytes a second, everything sent and received for it: the files' data, the peer protocol and trackers, as a
    /// network monitor counts it.
    pub wire_download_rate: u64,
    pub wire_upload_rate: u64,
    /// The files' data downloaded and uploaded since it was started.
    pub downloaded: u64,
    pub uploaded: u64,
    pub peers: u32,
    pub seeds: u32,
    pub trackers: Vec<Tracker>,
    /// Why it stopped: a file it couldn't write, say.
    pub error: Option<String>,
    /// Why the resume data it was started from was refused, in libtorrent's words (a file missing, another size): its
    /// files changed since, and it checks them all again.
    pub files_changed: Option<String>,
    /// While it downloads, each of its pieces in order; empty otherwise.
    pub pieces: Vec<Piece>,
}

/// One of a downloading torrent's pieces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    /// Only in files left out.
    NotWanted,
    Had,
    Missing,
    /// Missing, and no peer connected has it: only said while some are connected.
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    /// Just added: libtorrent looks whether its resume data still fits its files, a moment, before it goes on (or
    /// checks them, if they don't). What it has isn't known yet.
    Starting,
    /// Checking its files on disk, this fraction so far.
    Checking(f32),
    Downloading,
    /// Every file wanted is downloaded and checked; it uploads to peers until it's paused or removed.
    Complete,
    Paused,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tracker {
    pub url: String,
    pub answer: TrackerAnswer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackerAnswer {
    NotYet,
    /// It answered, with this many peers.
    Working(u32),
    /// It refused the torrent, in its own words.
    Refused(String),
    /// It couldn't be reached, or answered with an error.
    Unreachable(String),
}

/// A peer a download is connected to.
#[derive(Debug, Clone, PartialEq)]
pub struct Peer {
    /// "ip:port", or "[ip]:port" for IPv6.
    pub address: String,
    /// The program it says it is, as it names itself.
    pub client: String,
    /// In bytes a second, the files' data only.
    pub download_rate: u64,
    pub upload_rate: u64,
    /// How much of the torrent it has, from 0 to 1.
    pub progress: f32,
}

/// What kind of torrent `make_torrent` makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    V1,
    Hybrid,
    V2,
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

/// A .torrent file of a folder's files (or of one file), hashed by libtorrent, with pieces of `piece_size` bytes (0
/// for libtorrent's choice), private when asked (no DHT, no local discovery: only its trackers, here none). For tests,
/// which need torrents whose pieces match real files.
pub fn make_torrent(
    folder: &Path,
    kind: Kind,
    piece_size: u32,
    private: bool,
) -> Result<Vec<u8>, String> {
    let kind = match kind {
        Kind::V1 => 1,
        Kind::V2 => 2,
        Kind::Hybrid => 0,
    };
    let made = ffi::make_torrent(&folder.to_string_lossy(), kind, piece_size, private);
    if made.ok {
        Ok(made.torrent)
    } else {
        Err(made.error)
    }
}

/// One libtorrent session, which reads and downloads share. It ends with `close`, or when it's dropped.
pub struct Session {
    inner: cxx::UniquePtr<ffi::Session>,
}

impl Session {
    pub fn new(settings: &Settings) -> Result<Self, String> {
        let inner = ffi::new_session(&session_settings(settings));
        if inner.is_null() {
            return Err("libtorrent's session couldn't start".to_owned());
        }
        Ok(Self { inner })
    }

    /// Runs with these settings from now on, its downloads and reads going on: a new port moves its listening sockets
    /// and the router's forwarding with it, the speed limits change at once, and so on. `limit_local_peers` stays as
    /// it started.
    pub fn apply(&self, settings: &Settings) {
        self.session().apply_settings(&session_settings(settings));
    }

    /// What it knows of its network now.
    pub fn network(&self) -> Network {
        let state = self.session().network();
        let by = if state.by_upnp {
            PortMapper::Upnp
        } else {
            PortMapper::NatPmp
        };
        Network {
            listening: state.listening,
            failures: state
                .failures
                .into_iter()
                .map(|failure| ListenFailure {
                    port: failure.port,
                    taken: failure.taken,
                    error: failure.error,
                })
                .collect(),
            forwarding: match state.forwarding {
                1 => Forwarding::NoAnswer,
                2 => Forwarding::Forwarded {
                    port: state.forwarded_port,
                    by,
                },
                3 => Forwarding::Failed {
                    error: state.forwarding_error,
                    by,
                },
                _ => Forwarding::NotAsked,
            },
            connected_in_v4: state.connected_in_v4,
            connected_in_v6: state.connected_in_v6,
            proxy_error: Some(state.proxy_error).filter(|error| !error.is_empty()),
        }
    }

    fn session(&self) -> &ffi::Session {
        // Never null: `new` refuses a null one.
        self.inner.as_ref().expect("a session made by `new`")
    }

    /// What a magnet link's torrent holds, asked of its peers, waiting at most `wait` for one to send the metadata,
    /// and giving up as soon as `stopped` says so.
    pub fn read_magnet(
        &self,
        link: &str,
        wait: Duration,
        stopped: impl Fn() -> bool,
    ) -> Result<Contents, ReadError> {
        if stopped() {
            return Err(ReadError::Stopped);
        }
        // Where libtorrent would save the torrent's files: a read takes none of them, so it never writes there.
        let work_folder = std::env::temp_dir();
        let started = self
            .session()
            .start_read(link.trim(), &work_folder.to_string_lossy());
        if !started.ok {
            return Err(if started.not_a_magnet {
                ReadError::NotAMagnet(started.error)
            } else {
                ReadError::Engine(started.error)
            });
        }
        let _ending = EndRead {
            session: self.session(),
            id: started.id,
        };
        let deadline = Instant::now() + wait;
        loop {
            let polled = self.session().poll_read(started.id);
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

    /// Starts a download, straight into its folder. A key the session has already is left as it is.
    pub fn start(&self, download: &Download<'_>) -> Result<(), String> {
        let error = self.session().start_download(&ffi::DownloadParams {
            key: download.key,
            metadata: download.metadata.to_vec(),
            save_path: download.folder.to_string_lossy().into_owned(),
            wanted: download.wanted.to_vec(),
            trackers: download.trackers.to_vec(),
            resume_data: download.resume_data.map(<[u8]>::to_vec).unwrap_or_default(),
            upload_only: download.upload_only,
            file_paths: download.file_paths.to_vec(),
        });
        failure(error)
    }

    pub fn pause(&self, key: i64) {
        self.session().pause_download(key);
    }

    /// Lets a paused download go on, or one stopped on an error try again.
    pub fn resume(&self, key: i64) {
        self.session().resume_download(key);
    }

    /// Takes a download out of the session, deleting what it downloaded with `delete_files` and returning once that's
    /// done.
    pub fn remove(&self, key: i64, delete_files: bool) -> Result<(), String> {
        failure(self.session().remove_download(key, delete_files))
    }

    /// Renames one or more files of an active download in place (paths in the torrent's non-pad file order).
    pub fn rename_files(&self, key: i64, file_paths: &[String]) -> Result<(), String> {
        failure(self.session().rename_download_files(key, file_paths))
    }

    /// Deletes what a torrent the session doesn't have downloaded into `folder`: its files and what libtorrent kept
    /// beside them (the pieces of files not wanted).
    pub fn delete_files(
        &self,
        metadata: &[u8],
        folder: &Path,
        file_paths: &[String],
    ) -> Result<(), String> {
        failure(self.session().delete_download_files(
            metadata,
            &folder.to_string_lossy(),
            file_paths,
        ))
    }

    /// Every download, as it is now.
    pub fn statuses(&self) -> Vec<Status> {
        self.session()
            .download_statuses()
            .into_iter()
            .map(status_of)
            .collect()
    }

    /// How many bytes of each file are downloaded and checked, whole pieces only, in the torrent's order without
    /// padding. `None` for a key the session hasn't.
    pub fn file_progress(&self, key: i64) -> Option<Vec<u64>> {
        let progress = self.session().file_progress(key);
        progress.found.then_some(progress.bytes)
    }

    /// The peers a download is connected to now; none for a key the session hasn't.
    pub fn peers(&self, key: i64) -> Vec<Peer> {
        self.session()
            .download_peers(key)
            .into_iter()
            .map(|peer| Peer {
                address: peer.address,
                client: peer.client,
                download_rate: peer.download_rate,
                upload_rate: peer.upload_rate,
                progress: peer.progress,
            })
            .collect()
    }

    /// Each download's resume data, as libtorrent writes it: the pieces it has, the blocks of those it's downloading
    /// (written to its files first) and its counts, for `Download::resume_data` at the next start. Waits for the
    /// answers, 10 seconds at most. With `changed_only`, a download that hasn't changed since its last gives none; a
    /// key the session hasn't gives none.
    pub fn resume_data(&self, keys: &[i64], changed_only: bool) -> Vec<(i64, Vec<u8>)> {
        self.session()
            .save_resume_data(keys, changed_only)
            .into_iter()
            .map(|answer| (answer.key, answer.bytes))
            .collect()
    }

    /// The port it listens on, `None` until it does.
    pub fn listen_port(&self) -> Option<u16> {
        Some(self.session().listen_port()).filter(|port| *port != 0)
    }

    /// Connects a download to a peer, as if a tracker had named it.
    pub fn connect_peer(&self, key: i64, peer: SocketAddr) {
        self.session()
            .connect_peer(key, &peer.ip().to_string(), peer.port());
    }

    /// Ends the session, telling the trackers, and waits a moment for them. Reads and downloads end with it.
    pub fn close(&self) {
        self.session().close();
    }
}

/// Ends a read however it ended: its torrent leaves the session.
struct EndRead<'a> {
    session: &'a ffi::Session,
    id: u64,
}

impl Drop for EndRead<'_> {
    fn drop(&mut self) {
        self.session.end_read(self.id);
    }
}

fn session_settings(settings: &Settings) -> ffi::SessionSettings {
    ffi::SessionSettings {
        listen_interfaces: settings.listen_interfaces.clone(),
        port_forwarding: settings.port_forwarding,
        dht: settings.dht,
        local_discovery: settings.local_discovery,
        download_limit: settings.download_limit.unwrap_or(0),
        upload_limit: settings.upload_limit.unwrap_or(0),
        encryption: match settings.encryption {
            Encryption::Allowed => 0,
            Encryption::Required => 1,
            Encryption::Refused => 2,
        },
        peers_per_torrent: settings.peers_per_torrent.unwrap_or(0),
        proxy_host: settings
            .proxy
            .as_ref()
            .map(|proxy| proxy.host.clone())
            .unwrap_or_default(),
        proxy_port: settings.proxy.as_ref().map_or(0, |proxy| proxy.port),
        proxy_user: settings
            .proxy
            .as_ref()
            .map(|proxy| proxy.user.clone())
            .unwrap_or_default(),
        proxy_password: settings
            .proxy
            .as_ref()
            .map(|proxy| proxy.password.clone())
            .unwrap_or_default(),
        limit_local_peers: settings.limit_local_peers,
    }
}

fn failure(error: String) -> Result<(), String> {
    if error.is_empty() { Ok(()) } else { Err(error) }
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
        trackers: read.trackers,
        torrent: read.torrent,
    }
}

fn status_of(status: ffi::DownloadStatus) -> Status {
    Status {
        key: status.key,
        phase: match status.phase {
            0 => Phase::Checking(status.checked),
            1 => Phase::Downloading,
            2 => Phase::Complete,
            4 => Phase::Starting,
            _ => Phase::Paused,
        },
        done: status.done,
        wanted: status.wanted,
        download_rate: status.download_rate,
        upload_rate: status.upload_rate,
        wire_download_rate: status.wire_download_rate,
        wire_upload_rate: status.wire_upload_rate,
        downloaded: status.downloaded,
        uploaded: status.uploaded,
        peers: status.peers,
        seeds: status.seeds,
        trackers: status
            .trackers
            .into_iter()
            .map(|tracker| Tracker {
                answer: match tracker.answer {
                    1 => TrackerAnswer::Working(tracker.peers),
                    2 => TrackerAnswer::Refused(tracker.message),
                    3 => TrackerAnswer::Unreachable(tracker.message),
                    _ => TrackerAnswer::NotYet,
                },
                url: tracker.url,
            })
            .collect(),
        error: Some(status.error).filter(|error| !error.is_empty()),
        files_changed: Some(status.files_changed).filter(|why| !why.is_empty()),
        pieces: status
            .pieces
            .iter()
            .map(|code| match code {
                0 => Piece::NotWanted,
                1 => Piece::Had,
                3 => Piece::Unavailable,
                _ => Piece::Missing,
            })
            .collect(),
    }
}
