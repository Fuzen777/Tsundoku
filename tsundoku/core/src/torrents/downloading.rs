//! Downloading torrents. Start puts a ready torrent in line, with the folder the rules give it then; the line hands as
//! many as Settings → Torrents says to the engine, each once its drive has room for what it still needs besides what
//! the torrents running there still need, and the others wait (a torrent's own count, apart from the Downloads
//! queue's). A thread asks the engine how they are every second while any runs or waits, which the UI hears as
//! progress: checking, downloading, speeds, peers and time left. Nothing moving for a minute is Stalled, a wait
//! rather than a failure; a tracker's refusal with nothing coming from elsewhere is a failure, in the tracker's own
//! words. Stop pauses it, keeping its data; Resume puts it back in line. Once every file picked is complete it leaves
//! the engine, Finished. One that was running when the app closed comes back stopped, and Resume goes on from where
//! it was.
//!
//! What the engine says of a torrent (its resume data: the pieces it has, and the blocks of those it's in the middle of)
//! is kept when it stops, finishes or leaves the engine, every minute while it runs, and for each one the engine has
//! when the app closes: started from it, the engine goes on without checking its files, unless they changed since.
//!
//! The engine starts its session at the first read or the first start, with the port picked then and kept in
//! settings.json, and keeps it until `shut_down`.

use std::collections::HashMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::net::{Ipv4Addr, TcpListener, UdpSocket};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use ts_rs::TS;

use super::seeding::{self, SeedingTarget};
use super::{
    Contents, Deletion, EnginePhase, EnginePiece, EngineSettings, EngineStatus, Entry,
    NetworkStatus, PeerStatus, TorrentError, TorrentJob, TorrentState, Torrents, TrackerAnswer,
    TrackerStatus, find, milliseconds_since_epoch, proxy, seconds_since_epoch, shown_name,
};
use crate::debug_log::{self, Area};
use crate::downloads::{DownloadError, Hold};
use crate::history::HistoryError;
use crate::passwords::Password;
use crate::room;
use crate::settings::{
    AfterUnpacking, InvalidTorrentSetting, NO_LIMIT, SeedingSettings, TorrentHealthSettings,
    TorrentOptions, TorrentRoot, TorrentSettings,
};
use crate::sync::lock;

/// How long a running torrent goes without anything moving before it's Stalled.
pub const STALLED_AFTER: Duration = Duration::from_secs(60);

/// One completed existing file of a torrent returned by `Torrents::preview_entries`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentPreviewFile {
    pub file_index: Option<u32>,
    pub history_download: Option<(i64, u32)>,
    pub path: PathBuf,
    pub size: Option<u64>,
}

/// The most cells a downloading torrent's piece map has (`piece_map`): fewer for a torrent of fewer pieces.
pub const PIECE_CELLS: usize = 200;

/// How often the engine is asked how its torrents are, while any runs or waits.
pub const FOLLOW_EVERY: Duration = Duration::from_secs(1);

/// How often a running torrent's resume data is kept, when anything changed: should the app end without closing (a
/// crash), what it downloaded since is fetched again, nothing more.
pub const RESUME_DATA_EVERY: Duration = Duration::from_secs(60);

/// How long a torrent without room waits before its drive is looked at again, besides each time the line moves.
const RECHECK_MS: i64 = 30_000;

/// The range the engine's port is picked from the first time: below the ports Windows hands out for its own connections
/// (49152 and up), and away from BitTorrent's old 6881 to 6889, which some providers slow down.
const FIRST_PORT: u16 = 20_000;
const LAST_PORT: u16 = 49_151;
const PORT_PICK_ATTEMPTS: usize = 32;

/// How a torrent's download is coming along.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TorrentProgress {
    #[ts(type = "number")]
    pub id: i64,
    /// Bytes of the files picked that are downloaded and checked, and their size. A file not picked never counts,
    /// even where it shares a piece with one that is.
    #[ts(type = "number")]
    pub done: u64,
    #[ts(type = "number")]
    pub wanted: u64,
    /// While the engine checks the files already in its folder: how far, from 0 to 1.
    pub checked: Option<f32>,
    /// In bytes a second, the files' data only: what its row shows and its time left comes from.
    #[ts(type = "number")]
    pub download_speed: u64,
    #[ts(type = "number")]
    pub upload_speed: u64,
    /// In bytes a second, everything sent and received for it, the peer protocol and trackers included: what the
    /// title bar's speeds add up, as a network monitor counts it.
    #[ts(type = "number")]
    pub wire_download_speed: u64,
    #[ts(type = "number")]
    pub wire_upload_speed: u64,
    /// The peers connected, and how many of them have the whole torrent.
    pub peers: u32,
    pub seeds: u32,
    /// Everything it downloaded and uploaded, over all its runs: its ratio is the second over the first.
    #[ts(type = "number")]
    pub downloaded: u64,
    #[ts(type = "number")]
    pub uploaded: u64,
    /// At its speed now; `None` while nothing comes.
    #[ts(type = "number | null")]
    pub seconds_left: Option<u64>,
    /// Running, but nothing moved either way for `STALLED_AFTER`: waiting for peers.
    pub stalled: bool,
    /// How long it seeded, over all its runs, counted only while it seeds.
    #[ts(type = "number")]
    pub seeded_seconds: u64,
    /// While it seeds: when it stops.
    pub seeding_target: Option<SeedingTarget>,
    /// While it downloads, once known: its row's color (`TorrentHealth`). `None` otherwise, and from each start until
    /// it's known.
    pub health: Option<TorrentHealth>,
    /// While it downloads, its pieces in order, in up to `PIECE_CELLS` cells, a letter each (`piece_map`): `h` all
    /// had, `p` some, `m` none, `u` one at least that no peer connected has (only said while some are connected), `-`
    /// only pieces left out. `None` otherwise.
    pub pieces: Option<String>,
}

/// How a downloading torrent is doing, by Settings → Torrents → Health Colors (`TorrentHealthSettings`): its row's
/// color. `Good` as soon as it downloads at the speed set or faster; `Slow` and `NoPeers` once that lasted as long as
/// set, no peers winning; until then, what it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum TorrentHealth {
    /// At the speed set or faster: green.
    Good,
    /// Slower than the speed set, for as long as set: amber.
    Slow,
    /// No peer connected, for as long as set: red.
    NoPeers,
}

/// What the details panel shows of a torrent: each file with how much of it is downloaded, the peers connected and the
/// trackers with their last answers.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TorrentDetails {
    #[ts(type = "number")]
    pub id: i64,
    /// Every file, in the torrent's order.
    pub files: Vec<TorrentFileProgress>,
    /// While it runs.
    pub peers: Vec<PeerStatus>,
    /// Each tracker with its last answer while it runs; not asked yet otherwise.
    pub trackers: Vec<TrackerStatus>,
}

/// One of a torrent's files, with how much of it is downloaded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TorrentFileProgress {
    pub path: String,
    #[ts(type = "number")]
    pub size: u64,
    pub picked: bool,
    /// Its bytes downloaded and checked; `None` when that isn't known (before it starts, once it stopped before a
    /// restart) and always for a file not picked, which is never shown as downloaded.
    #[ts(type = "number | null")]
    pub done: Option<u64>,
}

/// What's known of a torrent the engine runs now, kept while the app runs.
pub(super) struct Live {
    pub(super) progress: TorrentProgress,
    /// What it downloaded and uploaded before this run: the engine counts from 0 each time it's started or resumed.
    base_downloaded: u64,
    base_uploaded: u64,
    /// The engine's counts at the last look, to tell whether anything moved.
    seen_downloaded: u64,
    seen_uploaded: u64,
    last_moved: Instant,
    /// Since when it's been slower than Health Colors' speed, and without peers, while it downloads; when this run
    /// started or it was last checked otherwise, so the time counts from then.
    slow_since: Option<Instant>,
    no_peers_since: Option<Instant>,
    /// Its trackers with their last answers, as the engine said last.
    trackers: Vec<TrackerStatus>,
    /// While it seeds: when the engine last said so, to count the time it seeds.
    pub(super) seeding_seen: Option<Instant>,
}

impl Live {
    pub(super) fn new(entry: &Entry, now: Instant) -> Self {
        Self {
            progress: TorrentProgress {
                id: entry.id,
                done: entry.done,
                wanted: entry.wanted_bytes(),
                checked: None,
                download_speed: 0,
                upload_speed: 0,
                wire_download_speed: 0,
                wire_upload_speed: 0,
                peers: 0,
                seeds: 0,
                downloaded: entry.downloaded,
                uploaded: entry.uploaded,
                seconds_left: None,
                stalled: false,
                seeded_seconds: entry.seeding_ms / 1000,
                seeding_target: None,
                health: None,
                pieces: None,
            },
            base_downloaded: entry.downloaded,
            base_uploaded: entry.uploaded,
            seen_downloaded: 0,
            seen_uploaded: 0,
            last_moved: now,
            slow_since: Some(now),
            no_peers_since: Some(now),
            trackers: Vec::new(),
            seeding_seen: None,
        }
    }

    /// Its files are complete and it seeds from `now` on, until its target.
    pub(super) fn start_seeding(&mut self, entry: &Entry, rule: &SeedingSettings, now: Instant) {
        self.seeding_seen = Some(now);
        self.progress.seconds_left = None;
        self.progress.seeded_seconds = entry.seeding_ms / 1000;
        self.progress.seeding_target = Some(seeding::target(entry, rule));
    }

    /// Takes what the engine says now, judging its health by `health`.
    pub(super) fn update(
        &mut self,
        status: &EngineStatus,
        wanted: u64,
        health: &TorrentHealthSettings,
        now: Instant,
    ) {
        // Counts that went back started over: the engine resumed it.
        if status.downloaded < self.seen_downloaded || status.uploaded < self.seen_uploaded {
            self.base_downloaded += self.seen_downloaded;
            self.base_uploaded += self.seen_uploaded;
            self.seen_downloaded = 0;
            self.seen_uploaded = 0;
        }
        let moved =
            status.downloaded > self.seen_downloaded || status.uploaded > self.seen_uploaded;
        let checking = matches!(
            status.phase,
            EnginePhase::Checking { .. } | EnginePhase::Starting
        );
        if moved || checking {
            self.last_moved = now;
        }
        self.seen_downloaded = status.downloaded;
        self.seen_uploaded = status.uploaded;
        self.trackers.clone_from(&status.trackers);
        let progress = &mut self.progress;
        // While the engine looks at its resume data, what it has isn't known yet: it keeps what it had.
        let done = if status.phase == EnginePhase::Starting {
            progress.done
        } else {
            status.done.min(wanted)
        };
        progress.done = done;
        progress.wanted = wanted;
        progress.checked = match status.phase {
            EnginePhase::Checking { fraction } => Some(fraction.clamp(0.0, 1.0)),
            _ => None,
        };
        progress.download_speed = status.download_speed;
        progress.upload_speed = status.upload_speed;
        progress.wire_download_speed = status.wire_download_speed;
        progress.wire_upload_speed = status.wire_upload_speed;
        progress.peers = status.peers;
        progress.seeds = status.seeds;
        progress.downloaded = self.base_downloaded + status.downloaded;
        progress.uploaded = self.base_uploaded + status.uploaded;
        progress.seconds_left = (status.download_speed > 0 && done < wanted)
            .then(|| (wanted - done) / status.download_speed);
        progress.stalled = status.phase == EnginePhase::Downloading
            && now.saturating_duration_since(self.last_moved) >= STALLED_AFTER;
        self.progress.health = self.judge(status, health, now);
        self.progress.pieces = (status.phase == EnginePhase::Downloading
            && !status.pieces.is_empty())
        .then(|| piece_map(&status.pieces, PIECE_CELLS));
    }

    /// Its health now (`TorrentHealth`): only while it downloads, the times counted from when it started or was last
    /// checked.
    fn judge(
        &mut self,
        status: &EngineStatus,
        health: &TorrentHealthSettings,
        now: Instant,
    ) -> Option<TorrentHealth> {
        if status.phase != EnginePhase::Downloading {
            self.slow_since = Some(now);
            self.no_peers_since = Some(now);
            return None;
        }
        let long_enough = Duration::from_secs(health.slow_for_seconds.into());
        let lasted = |since: &mut Option<Instant>, holds: bool| {
            if !holds {
                *since = None;
                return false;
            }
            now.saturating_duration_since(*since.get_or_insert(now)) >= long_enough
        };
        let no_peers = lasted(&mut self.no_peers_since, status.peers == 0);
        let slow = lasted(
            &mut self.slow_since,
            status.download_speed < health.slow_below,
        );
        if no_peers {
            Some(TorrentHealth::NoPeers)
        } else if slow {
            Some(TorrentHealth::Slow)
        } else if status.download_speed >= health.slow_below {
            Some(TorrentHealth::Good)
        } else {
            self.progress.health
        }
    }
}

/// How far a torrent the engine doesn't run came, from what was kept: `None` before it started.
pub(super) fn progress_kept(entry: &Entry) -> Option<TorrentProgress> {
    entry.download_folder.as_ref()?;
    let wanted = entry.wanted_bytes();
    Some(TorrentProgress {
        id: entry.id,
        done: if matches!(entry.state, TorrentState::Finished | TorrentState::Seeding) {
            wanted
        } else {
            entry.done.min(wanted)
        },
        wanted,
        checked: None,
        download_speed: 0,
        upload_speed: 0,
        wire_download_speed: 0,
        wire_upload_speed: 0,
        peers: 0,
        seeds: 0,
        downloaded: entry.downloaded,
        uploaded: entry.uploaded,
        seconds_left: None,
        stalled: false,
        seeded_seconds: entry.seeding_ms / 1000,
        seeding_target: None,
        health: None,
        pieces: None,
    })
}

/// A downloading torrent's pieces drawn in `cells` cells at most, each over an equal run of pieces in order, as
/// `TorrentProgress::pieces` says: one with a piece no peer connected has is `u`, whatever else it holds, so a stretch
/// nobody can send shows; pieces left out don't count, and a cell of only those is `-`.
pub(super) fn piece_map(pieces: &[EnginePiece], cells: usize) -> String {
    let count = cells.min(pieces.len()).max(1);
    (0..count)
        .map(|cell| {
            let run = &pieces[cell * pieces.len() / count..(cell + 1) * pieces.len() / count];
            let wanted = run.iter().filter(|piece| **piece != EnginePiece::NotWanted);
            let (mut had, mut total) = (0, 0);
            for piece in wanted {
                match piece {
                    EnginePiece::Unavailable => return 'u',
                    EnginePiece::Had => had += 1,
                    _ => {}
                }
                total += 1;
            }
            match (had, total) {
                (_, 0) => '-',
                (0, _) => 'm',
                (had, total) if had == total => 'h',
                _ => 'p',
            }
        })
        .collect()
}

/// Its trackers' refusal, when one refused it and none works: the first refusal, in the tracker's own words.
fn refusal(trackers: &[TrackerStatus]) -> Option<TorrentError> {
    if trackers
        .iter()
        .any(|tracker| matches!(tracker.answer, TrackerAnswer::Working { .. }))
    {
        return None;
    }
    trackers.iter().find_map(|tracker| match &tracker.answer {
        TrackerAnswer::Refused { message } => Some(TorrentError::TrackerRefused {
            tracker: tracker.url.clone(),
            message: message.clone(),
        }),
        _ => None,
    })
}

/// How `Torrents::halt` leaves a torrent it pauses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Halt {
    /// Stop: Stopped, out of line.
    Stop,
    /// Pause Everything: Waiting, first in line, until the torrents are resumed.
    BackInLine,
}

/// Whether a thread should follow the engine: something downloads or seeds there, or waits in line while the torrents
/// aren't paused. A seed out of the engine while seeding is paused needs nothing.
fn needs_following(state: &Contents) -> bool {
    state.entries.iter().any(|entry| {
        (entry.state.runs_in_engine() && state.in_engine.contains(&entry.id))
            || (entry.state == TorrentState::Waiting && !state.paused.torrents)
    })
}

/// The drive of a folder, to add up what each drive's torrents need.
fn drive_key(folder: &str) -> String {
    room::drive_name(Path::new(folder)).to_lowercase()
}

/// A port from the range, as random as the standard library makes a map's keys.
fn random_port() -> u16 {
    let random = RandomState::new().build_hasher().finish();
    let span = u64::from(LAST_PORT - FIRST_PORT) + 1;
    FIRST_PORT + u16::try_from(random % span).unwrap_or(0)
}

fn can_bind_tcp_and_udp(port: u16) -> bool {
    let tcp = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port));
    let Ok(_tcp) = tcp else {
        return false;
    };
    let udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port));
    udp.is_ok()
}

fn pick_port_with(
    mut next_candidate: impl FnMut() -> u16,
    mut available: impl FnMut(u16) -> bool,
) -> u16 {
    let mut last = next_candidate();
    if available(last) {
        return last;
    }
    for _ in 1..PORT_PICK_ATTEMPTS {
        last = next_candidate();
        if available(last) {
            return last;
        }
    }
    last
}

/// Picks a random port in `FIRST_PORT..=LAST_PORT` that can bind on both TCP and UDP (avoiding Windows excluded ranges).
fn pick_free_port() -> u16 {
    pick_port_with(random_port, can_bind_tcp_and_udp)
}

impl Torrents {
    /// Start, for a torrent ready: it goes in line with the folder the rules give it now (or the one picked), and
    /// starts once its turn comes and its drive has room. A torrent of several files needs one picked. It downloads into
    /// a folder apart until complete when Settings → Torrents says (`moving`), its files moving into that folder then.
    pub fn start(&self, id: i64) -> Result<(), DownloadError> {
        self.start_one(id, true)
    }

    /// Starts every startable torrent in `ids`, skipping entries in another state or with nothing picked.
    pub fn start_many(&self, ids: &[i64]) -> Result<usize, DownloadError> {
        if self.root_not_chosen() {
            return Err(DownloadError::TorrentRootNotChosen);
        }
        let mut updated = 0usize;
        for id in super::unique_ids(ids) {
            match self.start_one(id, false) {
                Ok(()) => updated += 1,
                Err(
                    DownloadError::WrongState
                    | DownloadError::NotFound
                    | DownloadError::NothingPicked,
                ) => {}
                Err(error) => {
                    if updated > 0 {
                        self.schedule();
                        self.notify();
                    }
                    return Err(error);
                }
            }
        }
        if updated > 0 {
            self.schedule();
            self.notify();
        }
        Ok(updated)
    }

    fn start_one(&self, id: i64, finish: bool) -> Result<(), DownloadError> {
        if self.root_not_chosen() {
            return Err(DownloadError::TorrentRootNotChosen);
        }
        {
            let mut state = lock(&self.state);
            let entry = find(&mut state.entries, id)?;
            // Pressed while its file list is read: it starts once read.
            if entry.state == TorrentState::GettingFileList {
                if entry.start_when_read {
                    return Err(DownloadError::WrongState);
                }
                entry.start_when_read = true;
                self.store.update(entry)?;
                debug_log::write(
                    Area::Torrents,
                    format_args!("#{id} {} to start once read", shown_name(entry)),
                );
                if finish {
                    drop(state);
                    self.notify();
                }
                return Ok(());
            }
            if entry.state != TorrentState::Ready {
                return Err(DownloadError::WrongState);
            }
            if !entry.files.iter().flatten().any(|file| file.picked) {
                return Err(DownloadError::NothingPicked);
            }
            let (download_folder, move_to, extracted_to) = self.placed(entry)?;
            debug_log::write(
                Area::Torrents,
                format_args!(
                    "#{id} {} started, into {download_folder}{}{}",
                    shown_name(entry),
                    match &move_to {
                        Some(folder) => format!(", to move into {folder} once complete"),
                        None => String::new(),
                    },
                    match &extracted_to {
                        Some(folder) => format!(", extracting contents into {folder}"),
                        None => String::new(),
                    }
                ),
            );
            entry.download_folder = Some(download_folder);
            entry.move_to = move_to;
            entry.extracted_to = extracted_to;
            entry.extracted_paths.clear();
            entry.archives_unpacked = false;
            entry.cleanup_pending = false;
            entry.archives_cleaned = false;
            entry.start_when_read = false;
            entry.state = TorrentState::Waiting;
            entry.queued_at = Some(milliseconds_since_epoch());
            entry.problem = None;
            self.store.update(entry)?;
        }
        if finish {
            self.schedule();
            self.notify();
        }
        Ok(())
    }

    /// Where a torrent starting now downloads: `(download_folder, move_to, extracted_to)`. Pure-archive torrents with
    /// auto-extract enabled download (via Unfinished Torrents if enabled) into their torrent root folder
    /// (`torrent_root`: a rule's, else Settings → Torrents', else the download folder) and seed from there, while
    /// extracting only their contents into their rule/chosen destination (`extracted_to`). All other torrents place
    /// directly into their destination (`extracted_to = None`).
    fn placed(
        &self,
        entry: &Entry,
    ) -> Result<(String, Option<String>, Option<String>), DownloadError> {
        let wanted = self.wanted_folder(entry)?;
        let video = super::video_of(entry);
        let root = self.torrent_root(video.as_ref(), entry.rule_id.as_deref());
        if self.is_pure_archive_unpacking(entry) {
            let seed_folder = root.display().to_string();
            let (download_folder, move_to) = self.unfinished_for(entry.id, &seed_folder, &root);
            return Ok((download_folder, move_to, Some(wanted)));
        }
        // Into a folder apart until complete, as Settings → Torrents says, then moved into its own.
        let (download_folder, move_to) = self.unfinished_for(entry.id, &wanted, &root);
        Ok((download_folder, move_to, None))
    }

    /// A torrent's own folder: the one picked for it, else the one the rules give it now.
    pub(super) fn wanted_folder(&self, entry: &Entry) -> Result<String, DownloadError> {
        Ok(match &entry.folder {
            Some(folder) => folder.clone(),
            None => {
                let video = super::video_of(entry).ok_or(DownloadError::WrongState)?;
                self.destination(&video, entry.rule_id.as_deref()).folder
            }
        })
    }

    /// Restart, for a torrent started (waiting, downloading, paused, moving, seeding, finished, or needing attention
    /// once started): what it downloaded is deleted, in the folder apart and in its own, what was kept of it (its resume
    /// data, its counts, how long it seeded) is forgotten, and it goes back in line as if Start had just been pressed,
    /// into the folder picked for it or the one the rules give it now. Its history entry stays, since it was downloaded,
    /// and the next one is recorded once it's complete again. Returns once its files are deleted; when they can't all
    /// be, it's left paused, with nothing kept, so Resume downloads again what's gone, and the error says why.
    pub fn restart(&self, id: i64) -> Result<(), DownloadError> {
        let mut deletions = Vec::new();
        {
            let mut state = lock(&self.state);
            if state.closed {
                return Err(DownloadError::WrongState);
            }
            let index = state
                .entries
                .iter()
                .position(|entry| entry.id == id)
                .ok_or(DownloadError::NotFound)?;
            let entry = &state.entries[index];
            if entry.download_folder.is_none()
                || matches!(
                    entry.state,
                    TorrentState::GettingFileList | TorrentState::Ready
                )
            {
                return Err(DownloadError::WrongState);
            }
            let (download_folder, move_to, extracted_to) = self.placed(entry)?;
            let archives_cleaned = entry.archives_cleaned;
            // Its files stop moving, cleaning up, and unpacking: they're about to go.
            if let Some(mover) = state.moving.remove(&id) {
                mover.cancel();
            }
            if let Some(cleaning) = state.cleaning.remove(&id) {
                cleaning.cancel();
            }
            if let Some(finishing) = state.finishing.get(&id) {
                finishing.cancel();
            }
            if state.in_engine.remove(&id) {
                deletions.push(Deletion::InEngine(id));
            } else if !archives_cleaned && let Ok(job) = self.job_for(&state.entries[index]) {
                // Moving, or stopped partway through a move: those already in its own folder too. Before it moves,
                // nothing of it is there.
                let entry = &state.entries[index];
                let moved_some = entry.state == TorrentState::Moving
                    || matches!(entry.problem, Some(TorrentError::MoveFailed { .. }));
                if let Some(folder) = entry.move_to.as_ref().filter(|_| moved_some) {
                    deletions.push(Deletion::Left(TorrentJob {
                        folder: PathBuf::from(folder),
                        ..job.clone()
                    }));
                }
                deletions.push(Deletion::Left(job));
            }
            state.live.remove(&id);
            state.holds.remove(&id);
            state.unpack_problems.remove(&id);
            state.files_changed.remove(&id);
            state.resume_kept.remove(&id);
            state.present_files.remove(&id);
            // Started again once its files are gone (`schedule` passes it by meanwhile).
            state.restarting.insert(id);
            let entry = &mut state.entries[index];
            if let Some(hash) = entry.hash() {
                self.store.forget_resume_data(hash);
            }
            debug_log::write(
                Area::Torrents,
                format_args!(
                    "#{id} {} restarted from zero: its files deleted, then into {download_folder}{}",
                    shown_name(entry),
                    match &move_to {
                        Some(folder) => format!(", to move into {folder} once complete"),
                        None => String::new(),
                    }
                ),
            );
            entry.download_folder = Some(download_folder);
            entry.move_to = move_to;
            entry.extracted_to = extracted_to;
            entry.extracted_paths.clear();
            entry.archives_unpacked = false;
            entry.cleanup_pending = false;
            entry.archives_cleaned = false;
            entry.moving_then = None;
            entry.state = TorrentState::Waiting;
            entry.queued_at = Some(milliseconds_since_epoch());
            entry.problem = None;
            entry.start_when_read = false;
            entry.done = 0;
            entry.downloaded = 0;
            entry.uploaded = 0;
            entry.finished_at = None;
            entry.history_id = None;
            entry.seeding_ms = 0;
            entry.seed_past_target = false;
            if let Err(error) = self.store.update(entry) {
                state.restarting.remove(&id);
                return Err(error);
            }
        }
        self.notify();
        // Outside the lock: deleting waits until the files are gone.
        let mut first_error = None;
        for deletion in deletions {
            let deleted = match &deletion {
                Deletion::InEngine(id) => self.engine.remove(*id, true),
                Deletion::Left(job) => self.engine.delete_files(job),
            };
            if let Err(error) = deleted {
                debug_log::write(
                    Area::Torrents,
                    format_args!("#{id}: couldn't delete a restarted torrent's files: {error}"),
                );
                first_error.get_or_insert(DownloadError::Torrent {
                    error: TorrentError::FilesNotDeleted {
                        detail: error.to_string(),
                    },
                });
            }
        }
        {
            let mut state = lock(&self.state);
            state.restarting.remove(&id);
            // What's left is checked when it's resumed, and what's gone downloaded again.
            if first_error.is_some()
                && let Ok(entry) = find(&mut state.entries, id)
                && entry.state == TorrentState::Waiting
            {
                entry.state = TorrentState::Stopped;
                entry.queued_at = None;
                let _ = self.store.update(entry);
            }
        }
        self.schedule();
        self.notify();
        first_error.map_or(Ok(()), Err)
    }

    /// Stop, for a torrent running or waiting in line: it's paused, keeping what it downloaded and its resume data, and
    /// frees its turn. Returns once its resume data is kept.
    pub fn stop(&self, id: i64) -> Result<(), DownloadError> {
        self.halt(id, Halt::Stop)
    }

    /// Stops every waiting or running torrent in `ids`, keeping resume data and notifying once at the end.
    pub fn stop_many(&self, ids: &[i64]) -> Result<usize, DownloadError> {
        let mut updated = 0usize;
        let mut running_ids = Vec::new();
        for id in super::unique_ids(ids) {
            match self.halt_one(id, Halt::Stop, false) {
                Ok(running) => {
                    updated += 1;
                    if running {
                        running_ids.push(id);
                    }
                }
                Err(DownloadError::WrongState | DownloadError::NotFound) => {}
                Err(error) => {
                    if !running_ids.is_empty() {
                        self.keep_resume_data(&running_ids, false);
                    }
                    if updated > 0 {
                        self.schedule();
                        self.notify();
                    }
                    return Err(error);
                }
            }
        }
        if !running_ids.is_empty() {
            self.keep_resume_data(&running_ids, false);
        }
        if updated > 0 {
            self.schedule();
            self.notify();
        }
        Ok(updated)
    }

    /// Pauses or resumes the torrents downloading for Pause Everything (`pause`), saved at once. Paused, none starts
    /// and no magnet link's file list starts being read (one being read is read to its end): each torrent running goes
    /// back in line, first, keeping what it downloaded and its resume data as Stop does, and every one waiting shows
    /// `Hold::Paused`. Resumed, the line goes on and the file lists waiting are read. A torrent paused by hand stays
    /// paused either way.
    pub fn set_paused(&self, paused: bool) -> Result<(), DownloadError> {
        if lock(&self.state).paused.torrents == paused {
            return Ok(());
        }
        self.settings
            .update(|settings| settings.paused.torrents = paused)
            .map_err(|error| DownloadError::Storage {
                detail: error.to_string(),
            })?;
        let running: Vec<i64> = {
            let mut state = lock(&self.state);
            state.paused.torrents = paused;
            state
                .entries
                .iter()
                .filter(|entry| paused && entry.state.is_running())
                .map(|entry| entry.id)
                .collect()
        };
        debug_log::write(
            Area::Torrents,
            format_args!(
                "torrents {} (Pause Everything)",
                if paused { "paused" } else { "resumed" }
            ),
        );
        for id in running {
            // One that ended meanwhile is left as it is.
            let _ = self.halt(id, Halt::BackInLine);
        }
        self.schedule();
        if !paused {
            self.read_waiting();
        }
        self.notify();
        Ok(())
    }

    /// Pauses or resumes seeding for Pause Everything (`pause`), saved at once. Paused, each torrent seeding stops
    /// sharing and leaves the engine, its counts and resume data kept as Stop Seeding keeps them, but stays Seeding with
    /// `Hold::Paused`, its time seeding not counted; one that completes meanwhile, or would seed again (Resume Seeding,
    /// Try Again, the next start), waits so too (`start_seeding`). Resumed, each seeds again from its resume data,
    /// until its target.
    pub fn set_seeding_paused(&self, paused: bool) -> Result<(), DownloadError> {
        if lock(&self.state).paused.seeding == paused {
            return Ok(());
        }
        self.settings
            .update(|settings| settings.paused.seeding = paused)
            .map_err(|error| DownloadError::Storage {
                detail: error.to_string(),
            })?;
        debug_log::write(
            Area::Torrents,
            format_args!(
                "seeding {} (Pause Everything)",
                if paused { "paused" } else { "resumed" }
            ),
        );
        if paused {
            self.pause_seeds();
        } else {
            self.resume_seeds();
        }
        self.notify();
        Ok(())
    }

    /// Takes every seed out of the engine, its counts brought up to date and its resume data kept, leaving it Seeding.
    fn pause_seeds(&self) {
        // The engine's latest, for what each uploaded and how long it seeded until now.
        let statuses = self.engine.statuses();
        let health = self.settings.get().torrents.health;
        let seeds: Vec<i64> = {
            let mut state = lock(&self.state);
            state.paused.seeding = true;
            let Contents {
                entries,
                live,
                resume_kept,
                in_engine,
                ..
            } = &mut *state;
            let now = Instant::now();
            let mut seeds = Vec::new();
            for entry in entries.iter_mut().filter(|entry| {
                entry.state == TorrentState::Seeding && in_engine.contains(&entry.id)
            }) {
                let id = entry.id;
                if let Some(mut running) = live.remove(&id) {
                    if let Some(status) = statuses.iter().find(|status| status.id == id) {
                        running.update(status, entry.wanted_bytes(), &health, now);
                        seeding::count_seeding_time(entry, &mut running, status, now);
                    }
                    entry.downloaded = running.progress.downloaded;
                    entry.uploaded = running.progress.uploaded;
                }
                resume_kept.remove(&id);
                self.engine.pause(id);
                let _ = self.store.update(entry);
                debug_log::write(
                    Area::Torrents,
                    format_args!(
                        "#{id} {} stops sharing while seeding is paused, {} uploaded in {} s",
                        shown_name(entry),
                        entry.uploaded,
                        entry.seeding_ms / 1000
                    ),
                );
                seeds.push(id);
            }
            seeds
        };
        self.keep_resume_data(&seeds, false);
        for id in &seeds {
            let _ = self.engine.remove(*id, false);
        }
        let mut state = lock(&self.state);
        for id in &seeds {
            state.in_engine.remove(id);
        }
    }

    /// Seeds again every seed the engine doesn't have, once seeding is resumed.
    fn resume_seeds(&self) {
        let any = {
            let mut state = lock(&self.state);
            state.paused.seeding = false;
            !state.closed
                && state
                    .entries
                    .iter()
                    .any(|entry| entry.state == TorrentState::Seeding)
        };
        if !any {
            return;
        }
        // Outside the list's lock: the first time, the port is picked and saved.
        self.prepare_engine();
        let rule = self.settings.get().torrents.seeding;
        {
            let mut state = lock(&self.state);
            if state.closed {
                return;
            }
            let now = Instant::now();
            let seeds: Vec<usize> = state
                .entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| {
                    entry.state == TorrentState::Seeding && !state.in_engine.contains(&entry.id)
                })
                .map(|(index, _)| index)
                .collect();
            for index in seeds {
                debug_log::write(
                    Area::Torrents,
                    format_args!(
                        "#{} {} seeds again, seeding resumed",
                        state.entries[index].id,
                        shown_name(&state.entries[index])
                    ),
                );
                self.start_seeding(&mut state, index, &rule, now);
            }
        }
        self.follow();
    }

    /// Stop (`Halt::Stop`), or Pause Everything for one running (`Halt::BackInLine`).
    fn halt(&self, id: i64, halt: Halt) -> Result<(), DownloadError> {
        let running = self.halt_one(id, halt, true)?;
        if running {
            self.keep_resume_data(&[id], false);
        }
        self.schedule();
        self.notify();
        Ok(())
    }

    fn halt_one(&self, id: i64, halt: Halt, _finish: bool) -> Result<bool, DownloadError> {
        let running = lock(&self.state)
            .entries
            .iter()
            .any(|entry| entry.id == id && entry.state.is_running());
        // The engine's latest, since its counts start over once it's paused.
        let health = self.settings.get().torrents.health;
        let latest = if running {
            self.engine
                .statuses()
                .into_iter()
                .find(|status| status.id == id)
        } else {
            None
        };
        {
            let mut state = lock(&self.state);
            let Contents {
                entries,
                live,
                holds,
                ..
            } = &mut *state;
            let entry = find(entries, id)?;
            match entry.state {
                TorrentState::Waiting if halt == Halt::Stop => {
                    holds.remove(&id);
                }
                TorrentState::Checking | TorrentState::Downloading => {
                    if let Some(mut running) = live.remove(&id) {
                        if let Some(status) = &latest {
                            running.update(status, entry.wanted_bytes(), &health, Instant::now());
                        }
                        entry.done = running.progress.done;
                        entry.downloaded = running.progress.downloaded;
                        entry.uploaded = running.progress.uploaded;
                    }
                    self.engine.pause(id);
                }
                _ => return Err(DownloadError::WrongState),
            }
            match halt {
                Halt::Stop => {
                    entry.state = TorrentState::Stopped;
                    entry.queued_at = None;
                }
                Halt::BackInLine => {
                    entry.state = TorrentState::Waiting;
                    // First in line, ahead of those that waited already, in the order added.
                    entry.queued_at = Some(0);
                }
            }
            self.store.update(entry)?;
            debug_log::write(
                Area::Torrents,
                format_args!(
                    "#{id} {} {}",
                    shown_name(entry),
                    match halt {
                        Halt::Stop => "stopped",
                        Halt::BackInLine => "back in line while the torrents are paused",
                    }
                ),
            );
            state.resume_kept.remove(&id);
        }
        Ok(running)
    }

    /// Resume, for a torrent stopped: it goes back in line, and on from where it was, from what was kept when it
    /// stopped; its files are checked again only if they changed meanwhile.
    pub fn resume(&self, id: i64) -> Result<(), DownloadError> {
        self.resume_one(id, true)
    }

    /// Resumes every stopped torrent in `ids`, skipping entries in another state and notifying once at the end.
    pub fn resume_many(&self, ids: &[i64]) -> Result<usize, DownloadError> {
        let mut updated = 0usize;
        for id in super::unique_ids(ids) {
            match self.resume_one(id, false) {
                Ok(()) => updated += 1,
                Err(DownloadError::WrongState | DownloadError::NotFound) => {}
                Err(error) => {
                    if updated > 0 {
                        self.schedule();
                        self.notify();
                    }
                    return Err(error);
                }
            }
        }
        if updated > 0 {
            self.schedule();
            self.notify();
        }
        Ok(updated)
    }

    fn resume_one(&self, id: i64, finish: bool) -> Result<(), DownloadError> {
        {
            let mut state = lock(&self.state);
            let entry = find(&mut state.entries, id)?;
            if entry.state != TorrentState::Stopped {
                return Err(DownloadError::WrongState);
            }
            entry.state = TorrentState::Waiting;
            entry.queued_at = Some(milliseconds_since_epoch());
            self.store.update(entry)?;
            debug_log::write(
                Area::Torrents,
                format_args!("#{id} {} resumed", shown_name(entry)),
            );
        }
        if finish {
            self.schedule();
            self.notify();
        }
        Ok(())
    }

    /// What the details panel shows of a torrent: its files' progress (from the engine while it has the torrent; whole
    /// once finished), its peers while it runs, and its trackers with their last answers.
    pub fn details(&self, id: i64) -> Result<TorrentDetails, DownloadError> {
        let (entry, running, in_engine, trackers) = {
            let state = lock(&self.state);
            let entry = state
                .entries
                .iter()
                .find(|entry| entry.id == id)
                .cloned()
                .ok_or(DownloadError::NotFound)?;
            let trackers = state
                .live
                .get(&id)
                .map(|live| live.trackers.clone())
                .unwrap_or_default();
            let running = entry.state.runs_in_engine();
            (entry, running, state.in_engine.contains(&id), trackers)
        };
        let bytes = if in_engine {
            self.engine.file_progress(id)
        } else {
            None
        };
        let finished = matches!(entry.state, TorrentState::Finished | TorrentState::Seeding);
        let files = entry
            .files
            .iter()
            .flatten()
            .enumerate()
            .map(|(index, file)| TorrentFileProgress {
                path: file.path.clone(),
                size: file.size,
                picked: file.picked,
                done: if !file.picked {
                    None
                } else if finished {
                    Some(file.size)
                } else {
                    bytes
                        .as_ref()
                        .and_then(|bytes| bytes.get(index))
                        .map(|done| (*done).min(file.size))
                },
            })
            .collect();
        let trackers = if trackers.is_empty() {
            entry
                .trackers
                .iter()
                .map(|url| TrackerStatus {
                    url: url.clone(),
                    answer: TrackerAnswer::NotYet,
                })
                .collect()
        } else {
            trackers
        };
        Ok(TorrentDetails {
            id,
            files,
            peers: if running {
                self.engine.peers(id)
            } else {
                Vec::new()
            },
            trackers,
        })
    }

    /// Resolves a completed (`Finished` or `Seeding`) torrent's primary existing file on disk (or its unpacked file for
    /// split-archive torrents) for `Open File`, `Show in Folder`, and single-torrent previewing.
    pub fn primary_file_path(&self, id: i64) -> Result<PathBuf, DownloadError> {
        let (
            state,
            download_folder,
            files,
            archives_unpacked,
            archives_cleaned,
            extracted_to,
            history_id,
        ) = {
            let state = lock(&self.state);
            let entry = state
                .entries
                .iter()
                .find(|entry| entry.id == id)
                .ok_or(DownloadError::NotFound)?;
            if !matches!(entry.state, TorrentState::Finished | TorrentState::Seeding) {
                return Err(DownloadError::WrongState);
            }
            (
                entry.state,
                entry.download_folder.clone(),
                entry.files.clone(),
                entry.archives_unpacked,
                entry.archives_cleaned,
                entry.extracted_to.clone(),
                entry.history_id,
            )
        };
        let _ = state;
        let mut unpacked_at = None;
        if archives_unpacked && let Some(hid) = history_id {
            match self.history.download_path(hid) {
                Ok(path) if path.is_file() => return Ok(path),
                Ok(path) => unpacked_at = Some(path),
                Err(HistoryError::FileMissing { path }) => unpacked_at = Some(PathBuf::from(path)),
                Err(_) => {}
            }
            if let Ok(hfiles) = self.history.files_of(hid)
                && let Some(first) = hfiles
                    .into_iter()
                    .find(|file| file.exists && Path::new(&file.path).is_file())
            {
                return Ok(PathBuf::from(first.path));
            }
        }
        let folder = download_folder.ok_or(DownloadError::WrongState)?;
        let root = Path::new(&folder);
        let mut first = None;
        for file in files.iter().flatten().filter(|file| file.picked) {
            let path = super::moving::inside(root, &file.path);
            if path.is_file() {
                return Ok(path);
            }
            first.get_or_insert(path);
        }
        // Its seeding archives were removed after unpacking: what it was is its unpacked files, which went too.
        let where_they_were = if archives_cleaned {
            unpacked_at
                .or_else(|| extracted_to.map(PathBuf::from))
                .or(first)
        } else {
            first
        };
        Err(self.files_not_there(id, where_they_were.unwrap_or_else(|| root.to_path_buf())))
    }

    /// Resolves a completed (`Finished` or `Seeding`) torrent's smart primary target for **Open File** (or double-click),
    /// delegating to `primary_file::choose_open_target` across unpacked history files or picked torrent files.
    pub fn primary_open_target(&self, id: i64) -> Result<PathBuf, DownloadError> {
        let (
            title,
            download_folder,
            files,
            archives_unpacked,
            archives_cleaned,
            extracted_to,
            history_id,
        ) = {
            let state = lock(&self.state);
            let entry = state
                .entries
                .iter()
                .find(|entry| entry.id == id)
                .ok_or(DownloadError::NotFound)?;
            if !matches!(entry.state, TorrentState::Finished | TorrentState::Seeding) {
                return Err(DownloadError::WrongState);
            }
            (
                entry
                    .custom_name
                    .clone()
                    .or_else(|| (!entry.name.trim().is_empty()).then(|| entry.name.clone())),
                entry.download_folder.clone(),
                entry.files.clone(),
                entry.archives_unpacked,
                entry.archives_cleaned,
                entry.extracted_to.clone(),
                entry.history_id,
            )
        };
        let mut unpacked_at = None;
        if archives_unpacked && let Some(hid) = history_id {
            match self.history.open_target(hid) {
                Ok(path) if path.exists() => return Ok(path),
                Ok(path) => unpacked_at = Some(path),
                Err(HistoryError::FileMissing { path }) => unpacked_at = Some(PathBuf::from(path)),
                Err(_) => {}
            }
        }
        let folder = download_folder.ok_or(DownloadError::WrongState)?;
        let root = Path::new(&folder);
        let mut first = None;
        let mut candidates = Vec::new();
        for file in files.iter().flatten().filter(|file| file.picked) {
            let path = super::moving::inside(root, &file.path);
            if path.is_file() {
                candidates.push(crate::primary_file::CandidateFile {
                    path,
                    size: Some(file.size),
                });
            } else {
                first.get_or_insert(path);
            }
        }
        if !candidates.is_empty() {
            let chosen =
                crate::primary_file::choose_open_target(&candidates, title.as_deref(), Some(root))
                    .unwrap_or_else(|| candidates[0].path.clone());
            return Ok(chosen);
        }
        let where_they_were = if archives_cleaned {
            unpacked_at
                .or_else(|| extracted_to.map(PathBuf::from))
                .or(first)
        } else {
            first
        };
        Err(self.files_not_there(id, where_they_were.unwrap_or_else(|| root.to_path_buf())))
    }

    /// Open File or Show in Folder didn't find a finished torrent's file at `path`. Its files are looked at now (for one
    /// whose seeding archives were removed after unpacking, what it unpacked), and one whose files are gone leaves
    /// Torrents for History now rather than at the next look (`LeftForHistory`); otherwise (a drive that can't be told
    /// about, a removed archive's file asked for while what it unpacked is there) it says plainly they aren't there.
    fn files_not_there(&self, id: i64, path: PathBuf) -> DownloadError {
        DownloadError::Torrent {
            error: if self.look_at_files_now(id) {
                TorrentError::LeftForHistory
            } else {
                TorrentError::FilesNotThere {
                    path: path.to_string_lossy().into_owned(),
                }
            },
        }
    }

    /// Resolves one completed picked file of a torrent by `file_index`, requiring it to be picked, finished downloading,
    /// and present on disk.
    pub fn file_path_at(&self, id: i64, file_index: u32) -> Result<PathBuf, DownloadError> {
        let (state, in_engine, download_folder, file) = {
            let state = lock(&self.state);
            let entry = state
                .entries
                .iter()
                .find(|entry| entry.id == id)
                .ok_or(DownloadError::NotFound)?;
            let file = entry
                .files
                .as_ref()
                .and_then(|files| files.get(file_index as usize))
                .cloned()
                .ok_or(DownloadError::NotFound)?;
            (
                entry.state,
                state.in_engine.contains(&id),
                entry.download_folder.clone(),
                file,
            )
        };
        if !file.picked
            || matches!(
                state,
                TorrentState::GettingFileList | TorrentState::Ready | TorrentState::Moving
            )
        {
            return Err(DownloadError::WrongState);
        }
        let finished = matches!(state, TorrentState::Finished | TorrentState::Seeding);
        if !finished {
            let done = if in_engine {
                self.engine
                    .file_progress(id)
                    .and_then(|progress| progress.get(file_index as usize).copied())
                    .unwrap_or(0)
            } else {
                0
            };
            if done < file.size {
                return Err(DownloadError::WrongState);
            }
        }
        let folder = download_folder.ok_or(DownloadError::WrongState)?;
        let path = super::moving::inside(Path::new(&folder), &file.path);
        if path.is_file() {
            Ok(path)
        } else if finished {
            Err(self.files_not_there(id, path))
        } else {
            Err(DownloadError::Torrent {
                error: TorrentError::FilesNotThere {
                    path: path.to_string_lossy().into_owned(),
                },
            })
        }
    }

    /// Lists all completed existing files belonging to `id` (including unpacked files for split-archive torrents) so
    /// Prev/Next navigation can step across multi-file torrents.
    pub fn preview_entries(
        &self,
        id: i64,
    ) -> Result<(String, Vec<TorrentPreviewFile>), DownloadError> {
        let (title, state, in_engine, download_folder, files, archives_unpacked, history_id) = {
            let state = lock(&self.state);
            let entry = state
                .entries
                .iter()
                .find(|entry| entry.id == id)
                .ok_or(DownloadError::NotFound)?;
            (
                shown_name(entry).to_owned(),
                entry.state,
                state.in_engine.contains(&id),
                entry.download_folder.clone(),
                entry.files.clone().unwrap_or_default(),
                entry.archives_unpacked,
                entry.history_id,
            )
        };
        if archives_unpacked
            && let Some(hid) = history_id
            && let Ok(hfiles) = self.history.files_of(hid)
        {
            let mapped: Vec<TorrentPreviewFile> = hfiles
                .into_iter()
                .filter(|file| file.exists && Path::new(&file.path).is_file())
                .map(|file| TorrentPreviewFile {
                    file_index: None,
                    history_download: Some((hid, file.position)),
                    path: PathBuf::from(&file.path),
                    size: file.size.and_then(|bytes| u64::try_from(bytes).ok()),
                })
                .collect();
            if !mapped.is_empty() {
                return Ok((title, mapped));
            }
        }
        let Some(folder) = download_folder else {
            return Ok((title, Vec::new()));
        };
        let finished = matches!(state, TorrentState::Finished | TorrentState::Seeding);
        let bytes = if !finished && in_engine {
            self.engine.file_progress(id)
        } else {
            None
        };
        let root = Path::new(&folder);
        let mut entries = Vec::new();
        for (index, file) in files.into_iter().enumerate() {
            if !file.picked {
                continue;
            }
            let complete = finished
                || bytes
                    .as_ref()
                    .and_then(|progress| progress.get(index).copied())
                    .is_some_and(|done| done >= file.size);
            if !complete {
                continue;
            }
            let path = super::moving::inside(root, &file.path);
            if path.is_file() {
                entries.push(TorrentPreviewFile {
                    file_index: u32::try_from(index).ok(),
                    history_download: None,
                    path,
                    size: Some(file.size),
                });
            }
        }
        Ok((title, entries))
    }

    /// How many torrents the engine runs now (checking or downloading): the close guard counts them as downloads.
    pub fn running_count(&self) -> usize {
        lock(&self.state)
            .entries
            .iter()
            .filter(|entry| entry.state.is_running())
            .count()
    }

    /// The app is closing: reads stop (to be read again at the next start), what each running or seeding torrent did is
    /// kept (a download comes back stopped, a seed seeds again), each one the engine has has its resume data kept, and
    /// the engine ends its session, telling the trackers. Nothing starts after it.
    pub fn shut_down(&self) {
        let busy = lock(&self.state)
            .entries
            .iter()
            .any(|entry| entry.state.runs_in_engine());
        let statuses = if busy {
            self.engine.statuses()
        } else {
            Vec::new()
        };
        let health = self.settings.get().torrents.health;
        let pausing: Vec<i64>;
        let in_engine: Vec<i64>;
        {
            let mut state = lock(&self.state);
            state.closed = true;
            for reading in state.reading.values() {
                reading.cancel.cancel();
            }
            for finishing in state.finishing.values() {
                finishing.cancel();
            }
            // Between two files, a copy under way deleted: saved as moving, they move on at the next start.
            for mover in state.moving.values() {
                mover.cancel();
            }
            for cleaning in state.cleaning.values() {
                cleaning.cancel();
            }
            let Contents { entries, live, .. } = &mut *state;
            let now = Instant::now();
            for entry in entries
                .iter_mut()
                .filter(|entry| entry.state.runs_in_engine())
            {
                if let Some(running) = live.get_mut(&entry.id) {
                    if let Some(status) = statuses.iter().find(|status| status.id == entry.id) {
                        running.update(status, entry.wanted_bytes(), &health, now);
                        if entry.state == TorrentState::Seeding {
                            seeding::count_seeding_time(entry, running, status, now);
                        }
                    }
                    entry.done = running.progress.done;
                    entry.downloaded = running.progress.downloaded;
                    entry.uploaded = running.progress.uploaded;
                }
                // Saved as it is: a download comes back stopped at the next start, a seed seeds again.
                let _ = self.store.update(entry);
            }
            pausing = entries
                .iter()
                .filter(|entry| entry.state.runs_in_engine())
                .map(|entry| entry.id)
                .collect();
            in_engine = state.in_engine.iter().copied().collect();
        }
        // Paused first, so nothing changes once their resume data is asked for: each goes on from there.
        for id in &pausing {
            self.engine.pause(*id);
        }
        self.keep_resume_data(&in_engine, false);
        self.engine.shut_down();
    }

    /// Asks the engine how its torrents are, at `now`: their progress goes to the listener; a download complete is
    /// recorded at once and seeds, or leaves the engine Finished when Settings → Torrents says not to seed; a seed whose
    /// stop rule is met leaves it Finished, and one whose files went missing is Files Missing; one stopped on an error or
    /// refused by its trackers needs attention; and the line moves on. The following thread calls it every second; tests
    /// call it with the time they want.
    pub fn tick(&self, now: Instant) {
        let busy = {
            let state = lock(&self.state);
            !state.closed
                && state
                    .entries
                    .iter()
                    .any(|entry| entry.state.runs_in_engine())
        };
        let statuses = if busy {
            self.engine.statuses()
        } else {
            Vec::new()
        };
        // The stop rule, read only when it may be needed, so a change applies to the torrents seeding now.
        let seeding_rule = {
            let completing = statuses
                .iter()
                .any(|status| status.phase == EnginePhase::Complete);
            let seeding = lock(&self.state)
                .entries
                .iter()
                .any(|entry| entry.state == TorrentState::Seeding);
            (completing || seeding).then(|| self.settings.get().torrents.seeding)
        };
        let health = if busy {
            self.settings.get().torrents.health
        } else {
            TorrentHealthSettings::default()
        };
        let after_seeding = if busy {
            self.settings.get().torrents.after_seeding_archives
        } else {
            AfterUnpacking::Keep
        };
        let mut changed = false;
        // Complete: recorded in the history at once.
        let mut finished = Vec::new();
        // Finished seeding with an extracted pure archive pending post-seeding cleanup.
        let mut cleanups = Vec::new();
        // Leaving the engine once their resume data is kept: done seeding, not seeding at all, or moving.
        let mut leaving = Vec::new();
        // Complete in the folder apart: their files move into their own once they've left the engine.
        let mut moves = Vec::new();
        // Seeds whose files went missing: they leave the engine, and what was kept of them is forgotten.
        let mut missing = Vec::new();
        let mut keep_now = Vec::new();
        // Paused on an error or a refusal, or seeding from now on: what it has is kept.
        let mut keep_all_now = Vec::new();
        let progress: Vec<TorrentProgress>;
        let due;
        {
            let mut state = lock(&self.state);
            if state.closed {
                return;
            }
            let seeding_paused = state.paused.seeding;
            let Contents {
                entries,
                live,
                holds,
                files_changed,
                resume_kept,
                in_engine,
                ..
            } = &mut *state;
            for status in &statuses {
                let Some(entry) = entries
                    .iter_mut()
                    .find(|entry| entry.id == status.id && entry.state.runs_in_engine())
                else {
                    continue;
                };
                let Some(running) = live.get_mut(&status.id) else {
                    continue;
                };
                let wanted = entry.wanted_bytes();
                running.update(status, wanted, &health, now);
                entry.done = running.progress.done;
                entry.downloaded = running.progress.downloaded;
                entry.uploaded = running.progress.uploaded;
                let before = entry.state;
                if let Some(why) = &status.files_changed
                    && !files_changed.contains_key(&entry.id)
                {
                    debug_log::write(
                        Area::Torrents,
                        format_args!(
                            "#{} {}: its files changed since it last ran, so they're checked again: {why}",
                            entry.id,
                            shown_name(entry)
                        ),
                    );
                    files_changed.insert(entry.id, why.clone());
                    changed = true;
                }
                if entry.state == TorrentState::Seeding {
                    let rule = seeding_rule.clone().unwrap_or_default();
                    match seeding::follow(entry, running, status, &rule, now) {
                        seeding::Seeds::On => {}
                        seeding::Seeds::Done => {
                            entry.state = TorrentState::Finished;
                            entry.seed_past_target = false;
                            if entry.extracted_to.is_some()
                                && after_seeding != AfterUnpacking::Keep
                                && !entry.archives_cleaned
                            {
                                entry.cleanup_pending = true;
                                cleanups.push(entry.id);
                            }
                            leaving.push(entry.id);
                        }
                        seeding::Seeds::FilesMissing(error) => {
                            // Mostly the user's own doing: once out of the engine, it leaves Torrents for History.
                            self.engine.pause(entry.id);
                            entry.state = TorrentState::FilesMissing;
                            entry.seed_past_target = false;
                            // The engine's error, else what changed when it checked them.
                            let detail = error
                                .or_else(|| files_changed.get(&entry.id).cloned())
                                .unwrap_or_else(|| "some of its pieces are missing".to_owned());
                            entry.problem = Some(TorrentError::FilesMissing {
                                detail,
                                seeding: true,
                            });
                            missing.push(entry.id);
                        }
                    }
                } else if let Some(error) = &status.error {
                    // Paused with its error; Try Again starts it again.
                    self.engine.pause(entry.id);
                    keep_all_now.push(entry.id);
                    entry.state = TorrentState::NeedsAttention;
                    entry.problem = Some(TorrentError::Download {
                        detail: error.clone(),
                    });
                } else {
                    match status.phase {
                        EnginePhase::Checking { .. } => entry.state = TorrentState::Checking,
                        EnginePhase::Downloading => {
                            entry.state = TorrentState::Downloading;
                            if running.progress.stalled
                                && let Some(refused) = refusal(&status.trackers)
                            {
                                self.engine.pause(entry.id);
                                keep_all_now.push(entry.id);
                                entry.state = TorrentState::NeedsAttention;
                                entry.problem = Some(refused);
                            }
                        }
                        EnginePhase::Complete if entry.move_to.is_some() => {
                            // Downloaded apart: it leaves the engine, its resume data kept, and its files move into
                            // its folder; its history entry and its archives come once they're there.
                            entry.finished_at = Some(seconds_since_epoch());
                            entry.done = wanted;
                            entry.state = TorrentState::Moving;
                            leaving.push(entry.id);
                            moves.push(entry.id);
                        }
                        EnginePhase::Complete => {
                            // Complete first: its history entry and its archives come now, whether it seeds or not.
                            entry.finished_at = Some(seconds_since_epoch());
                            entry.done = wanted;
                            finished.push(entry.id);
                            let rule = seeding_rule.clone().unwrap_or_default();
                            if !self.seeds_once_complete(entry, &rule) {
                                entry.state = TorrentState::Finished;
                                if entry.extracted_to.is_some()
                                    && after_seeding != AfterUnpacking::Keep
                                {
                                    entry.cleanup_pending = true;
                                }
                                leaving.push(entry.id);
                            } else if seeding_paused {
                                // A seed, out of the engine like the others until seeding is resumed.
                                entry.state = TorrentState::Seeding;
                                leaving.push(entry.id);
                            } else {
                                entry.state = TorrentState::Seeding;
                                running.start_seeding(entry, &rule, now);
                                keep_all_now.push(entry.id);
                            }
                        }
                        // Just resumed, as the engine may still say for a moment, or just handed over.
                        EnginePhase::Paused | EnginePhase::Starting => {}
                    }
                }
                if entry.state != before {
                    changed = true;
                    let _ = self.store.update(entry);
                    debug_log::write(
                        Area::Torrents,
                        format_args!(
                            "#{} {}: {}",
                            entry.id,
                            shown_name(entry),
                            match (&entry.state, &entry.problem) {
                                (TorrentState::NeedsAttention, Some(problem)) =>
                                    format!("needs attention, {problem}"),
                                (TorrentState::FilesMissing, Some(problem)) =>
                                    format!("Files Missing, no longer seeding: {problem}"),
                                (TorrentState::Seeding, _) if seeding_paused => format!(
                                    "complete, {} downloaded, {} uploaded: it seeds once seeding is resumed",
                                    entry.downloaded, entry.uploaded
                                ),
                                (TorrentState::Seeding, _) => format!(
                                    "complete, {} downloaded, {} uploaded: it seeds",
                                    entry.downloaded, entry.uploaded
                                ),
                                (TorrentState::Finished, _) if before == TorrentState::Seeding =>
                                    format!(
                                        "done seeding, {} uploaded in {} s",
                                        entry.uploaded,
                                        entry.seeding_ms / 1000
                                    ),
                                (TorrentState::Finished, _) => format!(
                                    "finished, {} downloaded, {} uploaded",
                                    entry.downloaded, entry.uploaded
                                ),
                                (TorrentState::Moving, _) => format!(
                                    "complete, {} downloaded, {} uploaded: it leaves the engine to move",
                                    entry.downloaded, entry.uploaded
                                ),
                                (other, _) => format!("{other:?}"),
                            }
                        ),
                    );
                }
            }
            live.retain(|id, _| {
                !leaving.contains(id)
                    && entries
                        .iter()
                        .any(|entry| entry.id == *id && entry.state.runs_in_engine())
            });
            // Every minute, what each torrent the engine runs has: its resume data, and its counts.
            for entry in entries
                .iter()
                .filter(|entry| entry.state.runs_in_engine() && in_engine.contains(&entry.id))
            {
                let kept_at = resume_kept.entry(entry.id).or_insert(now);
                if now.saturating_duration_since(*kept_at) >= RESUME_DATA_EVERY {
                    *kept_at = now;
                    keep_now.push(entry.id);
                    let _ = self.store.update(entry);
                }
            }
            resume_kept.retain(|id, _| {
                !leaving.contains(id)
                    && entries
                        .iter()
                        .any(|entry| entry.id == *id && entry.state.runs_in_engine())
            });
            let mut shown: Vec<TorrentProgress> = live
                .values()
                .map(|running| running.progress.clone())
                .collect();
            shown.sort_by_key(|progress| progress.id);
            progress = shown;
            let now_ms = milliseconds_since_epoch();
            due = holds.values().any(|hold| hold.until() <= now_ms);
        }
        if !progress.is_empty() {
            self.listener.progress(&progress);
        }
        // Leaving the engine once its resume data is kept, so seeding it again later checks nothing.
        if !leaving.is_empty() {
            self.keep_resume_data(&leaving, false);
        }
        for id in leaving.iter().chain(&missing) {
            let _ = self.engine.remove(*id, false);
        }
        if !leaving.is_empty() || !missing.is_empty() {
            let mut state = lock(&self.state);
            for id in leaving.iter().chain(&missing) {
                state.in_engine.remove(id);
            }
            // What was kept no longer fits its files: seeding again checks them.
            for id in &missing {
                if let Some(hash) = state
                    .entries
                    .iter()
                    .find(|entry| entry.id == *id)
                    .and_then(Entry::hash)
                {
                    self.store.forget_resume_data(hash);
                }
            }
        }
        // Seeds whose files went: done with, they leave for History.
        self.leave_for_history(&missing);
        self.keep_resume_data(&keep_all_now, false);
        self.keep_resume_data(&keep_now, true);
        // Its history entry, then its archives.
        for id in finished {
            self.spawn_finishing(id);
        }
        // Out of the engine, which lets go of its files: they move into its folder.
        for id in moves {
            self.spawn_move(id);
        }
        // Seeds whose quota was reached: their raw archives are disposed once the engine let go.
        for id in cleanups {
            self.maybe_spawn_cleanup(id);
        }
        if changed || due {
            // A torrent that finished or failed frees its turn.
            self.schedule();
        }
        if changed {
            self.notify();
        }
    }

    /// Starts the torrents waiting in line, oldest first, while fewer run than Settings → Torrents lets, each once its
    /// drive has room; one that hasn't waits (`Hold::NotEnoughRoom`), and the next one is tried. Then makes sure a
    /// thread follows the engine while anything runs or waits.
    pub(super) fn schedule(&self) {
        let waiting = {
            let state = lock(&self.state);
            !state.closed
                && !state.paused.torrents
                && state
                    .entries
                    .iter()
                    .any(|entry| entry.state == TorrentState::Waiting)
        };
        if waiting {
            // Outside the list's lock: the first time, the port is picked and saved.
            self.prepare_engine();
        }
        let mut changed = false;
        {
            let mut state = lock(&self.state);
            if state.closed {
                return;
            }
            let held_before = std::mem::take(&mut state.holds);
            // Paused by Pause Everything: nothing starts, and each one waiting says so (`paused_hold`).
            let paused = state.paused.torrents;
            let running = state
                .entries
                .iter()
                .filter(|entry| entry.state.is_running())
                .count();
            let at_once = self.settings.get().torrents.most_downloads_at_once();
            let mut free = at_once.saturating_sub(running);
            let mut line: Vec<(i64, i64)> = state
                .entries
                .iter()
                .filter(|entry| {
                    entry.state == TorrentState::Waiting && !state.restarting.contains(&entry.id)
                })
                .map(|entry| (entry.queued_at.unwrap_or(0), entry.id))
                .collect();
            line.sort_unstable();
            let mut reserved = self.reserved(&state);
            let now_ms = milliseconds_since_epoch();
            let now = Instant::now();
            for (_, id) in line {
                if free == 0 || paused {
                    break;
                }
                let Some(index) = state.entries.iter().position(|entry| entry.id == id) else {
                    continue;
                };
                if let Some(hold) = self.room_hold(&state.entries[index], &mut reserved, now_ms) {
                    state.holds.insert(id, hold);
                    continue;
                }
                free -= 1;
                changed = true;
                self.run(&mut state, index, now);
            }
            if state.holds.len() != held_before.len()
                || state.holds.keys().any(|id| !held_before.contains_key(id))
            {
                changed = true;
            }
        }
        if changed {
            self.notify();
        }
        self.follow();
    }

    /// Hands a torrent whose turn came to the engine, from its kept metadata and its resume data. One the engine has
    /// paused (stopped, or stopped on an error) is taken out and started again from what was kept when it was paused,
    /// rather than resumed, so that files changed meanwhile are checked again.
    fn run(&self, state: &mut Contents, index: usize, now: Instant) {
        let id = state.entries[index].id;
        let in_engine = state.in_engine.remove(&id);
        if in_engine {
            let _ = self.engine.remove(id, false);
        }
        let started = self
            .job_for(&state.entries[index])
            .and_then(|job| self.engine.start(&job));
        let entry = &mut state.entries[index];
        entry.queued_at = None;
        match started {
            Ok(()) => {
                entry.state = TorrentState::Downloading;
                debug_log::write(
                    Area::Torrents,
                    format_args!(
                        "#{id} {} {} by the engine",
                        shown_name(entry),
                        if in_engine { "taken again" } else { "taken" }
                    ),
                );
                let live = Live::new(entry, now);
                let _ = self.store.update(entry);
                state.in_engine.insert(id);
                state.live.insert(id, live);
                state.resume_kept.insert(id, now);
            }
            Err(problem) => {
                debug_log::write(
                    Area::Torrents,
                    format_args!("#{id} {} couldn't start: {problem}", shown_name(entry)),
                );
                entry.state = TorrentState::NeedsAttention;
                entry.problem = Some(problem);
                let _ = self.store.update(entry);
            }
        }
    }

    /// What the engine needs to download a torrent: its kept metadata, its folder, its files picked, its trackers, and
    /// its resume data when it ran before.
    pub(super) fn job_for(&self, entry: &Entry) -> Result<TorrentJob, TorrentError> {
        let metadata = entry
            .hash()
            .and_then(|hash| self.store.metadata(hash))
            .ok_or_else(|| TorrentError::Download {
                detail: "its metadata is missing from the data folder".to_owned(),
            })?;
        let folder = entry
            .download_folder
            .clone()
            .ok_or_else(|| TorrentError::Download {
                detail: "it has no folder".to_owned(),
            })?;
        Ok(TorrentJob {
            id: entry.id,
            metadata,
            folder: PathBuf::from(folder),
            wanted: entry
                .files
                .iter()
                .flatten()
                .map(|file| file.picked)
                .collect(),
            trackers: entry.trackers.clone(),
            resume_data: entry.hash().and_then(|hash| self.store.resume_data(hash)),
            upload_only: false,
            file_paths: entry
                .files
                .iter()
                .flatten()
                .map(|file| file.path.clone())
                .collect(),
        })
    }

    /// Asks the engine for these torrents' resume data and keeps it beside their metadata, for the next time each is
    /// started; one removed meanwhile is left out. Outside the list's lock: the engine waits for its answers.
    pub(super) fn keep_resume_data(&self, ids: &[i64], changed_only: bool) {
        if ids.is_empty() {
            return;
        }
        let answers = self.engine.resume_data(ids, changed_only);
        let state = lock(&self.state);
        for (id, bytes) in answers {
            let Some(entry) = state.entries.iter().find(|entry| entry.id == id) else {
                continue;
            };
            let Some(hash) = entry.hash() else {
                continue;
            };
            if let Err(error) = self.store.keep_resume_data(hash, &bytes) {
                debug_log::write(
                    Area::Torrents,
                    format_args!(
                        "#{id} {}: couldn't keep its resume data: {error}",
                        shown_name(entry)
                    ),
                );
            }
        }
    }

    /// What the torrents running on each drive still need, by the drive's name in lowercase.
    fn reserved(&self, state: &Contents) -> HashMap<String, u64> {
        let mut reserved = HashMap::new();
        for entry in state
            .entries
            .iter()
            .filter(|entry| entry.state.is_running())
        {
            let Some(folder) = &entry.download_folder else {
                continue;
            };
            let done = state
                .live
                .get(&entry.id)
                .map_or(entry.done, |live| live.progress.done);
            *reserved.entry(drive_key(folder)).or_insert(0) +=
                entry.wanted_bytes().saturating_sub(done);
        }
        reserved
    }

    /// Why a torrent whose turn came can't start: its drive hasn't room for what it still needs besides what the
    /// torrents started there still need. When it has, what it needs is set aside for the next one.
    fn room_hold(
        &self,
        entry: &Entry,
        reserved: &mut HashMap<String, u64>,
        now_ms: i64,
    ) -> Option<Hold> {
        let folder = entry.download_folder.as_deref()?;
        let needs = entry.wanted_bytes().saturating_sub(entry.done);
        let space = self.disks.free(Path::new(folder))?;
        let key = drive_key(folder);
        let others = reserved.get(&key).copied().unwrap_or(0);
        if let Some(short) = room::shortfall(&space, needs, others) {
            return Some(Hold::NotEnoughRoom {
                drive: short.drive,
                free: short.free,
                needed: short.needed,
                others: short.others,
                until: now_ms + RECHECK_MS,
            });
        }
        *reserved.entry(key).or_insert(0) += needs;
        None
    }

    /// Starts a thread that follows the engine every `follow_every` while anything runs, seeds or waits, unless one
    /// does.
    pub(super) fn follow(&self) {
        let Some(every) = self.follow_every else {
            return;
        };
        {
            let mut state = lock(&self.state);
            if state.following || state.closed || !needs_following(&state) {
                return;
            }
            state.following = true;
        }
        let me = self.me.clone();
        let spawned = thread::Builder::new()
            .name("torrent-engine".to_owned())
            .spawn(move || {
                loop {
                    thread::sleep(every);
                    let Some(torrents) = me.upgrade() else {
                        return;
                    };
                    torrents.tick(Instant::now());
                    let mut state = lock(&torrents.state);
                    if state.closed || !needs_following(&state) {
                        state.following = false;
                        return;
                    }
                }
            });
        if spawned.is_err() {
            lock(&self.state).following = false;
        }
    }

    /// Gives the engine its settings, once, before it's first used: the port is picked then and kept. Later changes
    /// reach it from `save_options`.
    pub(super) fn prepare_engine(&self) {
        self.configured.call_once(|| {
            let settings = self.engine_settings();
            debug_log::write(
                Area::Torrents,
                format_args!("the engine listens on port {}", settings.port),
            );
            self.engine.configure(&settings);
        });
    }

    /// Settings → Torrents as saved, for the engine, on the port kept (picked now if it has none).
    fn engine_settings(&self) -> EngineSettings {
        let port = self.kept_port();
        EngineSettings::of(
            &self.settings.get().torrents,
            port,
            lock(&self.proxy_password).clone(),
        )
    }

    /// Whether the engine looks peers up through the DHT, as Settings → Torrents has it now.
    pub(super) fn dht_on(&self) -> bool {
        EngineSettings::of(&self.settings.get().torrents, 0, None).dht
    }

    /// Settings → Torrents as it is now, with the port kept (picked now if it has none, so it shows).
    pub fn options(&self) -> TorrentOptions {
        let port = self.kept_port();
        let has_password = lock(&self.proxy_password).is_some();
        self.with_default_unfinished_folder(
            self.settings.get().torrents.options(port, has_password),
        )
    }

    /// Settings → Torrents' options with the torrents' root folder's Unfinished Torrents, which they show while no
    /// folder is picked, and the download folder, which Torrent Folder shows while it follows it.
    fn with_default_unfinished_folder(&self, mut options: TorrentOptions) -> TorrentOptions {
        options.default_unfinished_folder = self
            .torrent_root(None, None)
            .join(super::moving::UNFINISHED_FOLDER)
            .display()
            .to_string();
        options.download_folder = self
            .settings
            .get()
            .downloads
            .resolved_folder()
            .display()
            .to_string();
        options
    }

    /// Saves Settings → Torrents and applies it at once: the stop rule to the torrents seeding now (at the next look),
    /// how many download at once to the line, the rest to the engine, its session running on with them. A value it
    /// can't take is refused, changing nothing. The proxy's password is kept apart, encrypted (`proxy`), and goes with
    /// a proxy and a user name: without either, none is kept. Answers what was kept.
    pub fn save_options(&self, options: TorrentOptions) -> Result<TorrentOptions, DownloadError> {
        let port = self.kept_port();
        let before = self.settings.get().torrents;
        let typed_password = options
            .proxy
            .as_ref()
            .and_then(|proxy| proxy.password.clone());
        let saved = self
            .settings
            .update(|settings| {
                settings.torrents.apply(options)?;
                Ok::<_, InvalidTorrentSetting>(settings.torrents.clone())
            })
            .map_err(|error| DownloadError::Storage {
                detail: error.to_string(),
            })?
            .map_err(
                |InvalidTorrentSetting(setting)| DownloadError::InvalidTorrentSetting {
                    setting: setting.to_owned(),
                },
            )?;
        let password = match &saved.proxy {
            Some(proxy) if !proxy.user.is_empty() => typed_password.map(Password::new),
            _ => Some(None),
        };
        if let Some(password) = password {
            proxy::keep(&self.accounts_folder, password.as_ref()).map_err(|error| {
                DownloadError::Storage {
                    detail: error.to_string(),
                }
            })?;
            *lock(&self.proxy_password) = password;
        }
        let password = lock(&self.proxy_password).clone();
        let has_password = password.is_some();
        let port = saved.port.unwrap_or(port);
        self.engine
            .configure(&EngineSettings::of(&saved, port, password));
        debug_log::write(
            Area::Torrents,
            format_args!(
                "Settings → Torrents: {}",
                SettingsLine {
                    settings: &saved,
                    port,
                    has_password,
                }
            ),
        );
        // More at once starts those waiting in line; fewer stops nothing, and the next ones wait.
        self.schedule();
        // Auto-start torrents held while Torrent Folder was NotChosen start once the user chooses one.
        if before.root == TorrentRoot::NotChosen && saved.root != TorrentRoot::NotChosen {
            self.start_waiting_for_root();
        }
        if saved.root != before.root {
            self.notify();
        }
        // Turned on, or another folder: what's there now is remembered at once, to be left alone.
        if saved.folder != before.folder {
            self.look_in_folder(Instant::now());
        }
        // Opening magnet links and .torrent files: registered with Windows, or not, at once. Failing, the switches
        // stay as they were.
        if saved.handlers != before.handlers
            && let Err(error) = self.switch_handlers(before.handlers, saved.handlers)
        {
            let _ = self.switch_handlers(saved.handlers, before.handlers);
            let _ = self
                .settings
                .update(|settings| settings.torrents.handlers = before.handlers);
            return Err(DownloadError::Storage {
                detail: format!("couldn't register with Windows: {error}"),
            });
        }
        Ok(self.with_default_unfinished_folder(saved.options(port, has_password)))
    }

    /// What Settings → Torrents says of the engine's network: where it listens, the router's answer, whether a peer
    /// from outside connected in; nothing while no session runs.
    pub fn network_status(&self) -> NetworkStatus {
        let torrents = self.settings.get().torrents;
        let connected = lock(&self.state)
            .live
            .values()
            .any(|live| live.progress.peers > 0);
        NetworkStatus::of(
            self.engine.network(),
            torrents.port.unwrap_or_default(),
            torrents.proxy.is_some(),
            connected,
        )
    }

    /// The engine's port as settings.json keeps it, picked now if it has none.
    fn kept_port(&self) -> u16 {
        if let Some(port) = self.settings.get().torrents.port {
            return port;
        }
        let picked = pick_free_port();
        let _ = self.settings.update(|settings| {
            settings.torrents.port.get_or_insert(picked);
        });
        self.settings.get().torrents.port.unwrap_or(picked)
    }

    /// Starts `Ready` torrents that were queued for auto-start while `TorrentRoot::NotChosen`, clearing
    /// `start_when_read` on any that couldn't start (such as all files unticked before a root folder was chosen).
    fn start_waiting_for_root(&self) {
        let ids: Vec<i64> = {
            let state = lock(&self.state);
            state
                .entries
                .iter()
                .filter(|entry| entry.state == TorrentState::Ready && entry.start_when_read)
                .map(|entry| entry.id)
                .collect()
        };
        if ids.is_empty() {
            return;
        }
        let _ = self.start_many(&ids);
        let mut cleared = false;
        {
            let mut state = lock(&self.state);
            for entry in &mut state.entries {
                if ids.contains(&entry.id)
                    && entry.state == TorrentState::Ready
                    && entry.start_when_read
                {
                    entry.start_when_read = false;
                    let _ = self.store.update(entry);
                    cleared = true;
                }
            }
        }
        if cleared {
            self.notify();
        }
    }

    /// Looks at the waiting torrents' room again now, as the line does every 30 seconds.
    #[cfg(test)]
    pub(crate) fn check_room_again(&self) {
        self.schedule();
    }
}

/// A setting as the debug log says it.
fn on_or_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// Settings → Torrents as the debug log says it when saved: never the proxy's user name or password.
pub(super) struct SettingsLine<'a> {
    pub settings: &'a TorrentSettings,
    pub port: u16,
    pub has_password: bool,
}

impl std::fmt::Display for SettingsLine<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let saved = self.settings;
        let shown_limit =
            |limit: Option<u64>| limit.map_or("none".to_owned(), |limit| format!("{limit} B/s"));
        write!(
            formatter,
            "seeding {:?}, ratio {}, {} minutes, after seeding archives {:?}, download limit {}, upload limit {}, {}, {} peers per \
             torrent, port {}, port forwarding {}, DHT {}, local discovery {}, encryption {}, proxy {}, files from a \
             folder {}, unfinished torrents {}, torrent folder {}",
            saved.seeding.until,
            f64::from(saved.seeding.ratio_hundredths) / 100.0,
            saved.seeding.minutes,
            saved.after_seeding_archives,
            shown_limit(saved.download_limit),
            shown_limit(saved.upload_limit),
            if saved.downloads_at_once == NO_LIMIT {
                "unlimited".to_owned()
            } else {
                format!("{} at once", saved.downloads_at_once)
            },
            saved
                .peers_per_torrent
                .map_or("the engine's".to_owned(), |peers| peers.to_string()),
            self.port,
            on_or_off(saved.port_forwarding),
            on_or_off(saved.dht),
            on_or_off(saved.local_discovery),
            if saved.require_encryption {
                "required"
            } else {
                "allowed"
            },
            saved
                .proxy
                .as_ref()
                .map_or("none".to_owned(), |proxy| format!(
                    "{}:{}{}",
                    proxy.host,
                    proxy.port,
                    if self.has_password {
                        ", with a user name and a password"
                    } else if proxy.user.is_empty() {
                        ""
                    } else {
                        ", with a user name"
                    }
                )),
            match (&saved.folder.on, &saved.folder.folder) {
                (false, _) => "off".to_owned(),
                (true, folder) => format!(
                    "from {}{}",
                    folder.as_deref().unwrap_or("Downloads"),
                    if saved.folder.recycle {
                        ", to the Recycle Bin once added"
                    } else {
                        ""
                    }
                ),
            },
            match (&saved.unfinished.on, &saved.unfinished.folder) {
                (false, _) => "straight into their folders".to_owned(),
                (true, None) => "apart on their folders' drives".to_owned(),
                (true, Some(folder)) => format!("apart in {folder}"),
            },
            match &saved.root {
                TorrentRoot::NotChosen => "not chosen (starts blocked)".to_owned(),
                TorrentRoot::DownloadFolder => "the download folder".to_owned(),
                TorrentRoot::Folder { path } => path.clone(),
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_port_with_skips_unavailable_and_falls_back_to_last() {
        let mut candidates = [25_001u16, 25_002, 25_003].into_iter();
        let chosen = pick_port_with(|| candidates.next().unwrap(), |port| port == 25_003);
        assert_eq!(chosen, 25_003);

        let mut next = 30_000u16;
        let fallback = pick_port_with(
            || {
                next += 1;
                next
            },
            |_| false,
        );
        assert_eq!(
            fallback,
            30_000 + u16::try_from(PORT_PICK_ATTEMPTS).unwrap()
        );
    }

    #[test]
    fn can_bind_tcp_and_udp_rejects_port_bound_on_either_protocol() {
        let tcp = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
        let tcp_port = tcp.local_addr().unwrap().port();
        assert!(!can_bind_tcp_and_udp(tcp_port));
        drop(tcp);

        let udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
        let udp_port = udp.local_addr().unwrap().port();
        assert!(!can_bind_tcp_and_udp(udp_port));
        drop(udp);
    }
}
