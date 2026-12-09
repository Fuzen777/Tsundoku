//! Downloading torrents. Start puts a ready torrent in line, with the folder the rules give it then; the line hands
//! `DOWNLOADS_AT_ONCE` at a time to the engine, each once its drive has room for what it still needs besides what the
//! torrents running there still need, and the others wait (a torrent's own count, apart from the Downloads queue's). A
//! thread asks the engine how they are every second while any runs or waits, which the UI hears as progress: checking,
//! downloading, speeds, peers and time left. Nothing moving for a minute is Stalled, a wait rather than a failure;
//! a tracker's refusal with nothing coming from elsewhere is a failure, in the tracker's own words. Stop pauses it,
//! keeping its data; Resume puts it back in line. Once every file picked is complete it leaves the engine, Finished.
//! One that was running when the app closed comes back stopped, and Resume goes on from where it was.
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
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use ts_rs::TS;

use super::{
    Contents, DOWNLOADS_AT_ONCE, EnginePhase, EngineSettings, EngineStatus, Entry, PeerStatus,
    TorrentError, TorrentJob, TorrentState, Torrents, TrackerAnswer, TrackerStatus, find,
    milliseconds_since_epoch, seconds_since_epoch, shown_name,
};
use crate::debug_log::{self, Area};
use crate::downloads::{DownloadError, Hold};
use crate::room;
use crate::sync::lock;

/// How long a running torrent goes without anything moving before it's Stalled.
pub const STALLED_AFTER: Duration = Duration::from_secs(60);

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
    /// In bytes a second.
    #[ts(type = "number")]
    pub download_speed: u64,
    #[ts(type = "number")]
    pub upload_speed: u64,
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
    /// Its trackers with their last answers, as the engine said last.
    trackers: Vec<TrackerStatus>,
}

impl Live {
    fn new(entry: &Entry, now: Instant) -> Self {
        Self {
            progress: TorrentProgress {
                id: entry.id,
                done: entry.done,
                wanted: entry.wanted_bytes(),
                checked: None,
                download_speed: 0,
                upload_speed: 0,
                peers: 0,
                seeds: 0,
                downloaded: entry.downloaded,
                uploaded: entry.uploaded,
                seconds_left: None,
                stalled: false,
            },
            base_downloaded: entry.downloaded,
            base_uploaded: entry.uploaded,
            seen_downloaded: 0,
            seen_uploaded: 0,
            last_moved: now,
            trackers: Vec::new(),
        }
    }

    /// Takes what the engine says now.
    fn update(&mut self, status: &EngineStatus, wanted: u64, now: Instant) {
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
        progress.peers = status.peers;
        progress.seeds = status.seeds;
        progress.downloaded = self.base_downloaded + status.downloaded;
        progress.uploaded = self.base_uploaded + status.uploaded;
        progress.seconds_left = (status.download_speed > 0 && done < wanted)
            .then(|| (wanted - done) / status.download_speed);
        progress.stalled = status.phase == EnginePhase::Downloading
            && now.saturating_duration_since(self.last_moved) >= STALLED_AFTER;
    }
}

/// How far a torrent the engine doesn't run came, from what was kept: `None` before it started.
pub(super) fn progress_kept(entry: &Entry) -> Option<TorrentProgress> {
    entry.download_folder.as_ref()?;
    let wanted = entry.wanted_bytes();
    Some(TorrentProgress {
        id: entry.id,
        done: if entry.state == TorrentState::Finished {
            wanted
        } else {
            entry.done.min(wanted)
        },
        wanted,
        checked: None,
        download_speed: 0,
        upload_speed: 0,
        peers: 0,
        seeds: 0,
        downloaded: entry.downloaded,
        uploaded: entry.uploaded,
        seconds_left: None,
        stalled: false,
    })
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

/// Whether a thread should follow the engine: something runs, or waits in line.
fn needs_following(state: &Contents) -> bool {
    state
        .entries
        .iter()
        .any(|entry| entry.state.is_running() || entry.state == TorrentState::Waiting)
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

impl Torrents {
    /// Start, for a torrent ready: it goes in line with the folder the rules give it now (or the one picked), and
    /// starts once its turn comes and its drive has room. A torrent of several files needs one picked.
    pub fn start(&self, id: i64) -> Result<(), DownloadError> {
        {
            let mut state = lock(&self.state);
            let entry = find(&mut state.entries, id)?;
            // Pressed while its file list is read: it starts once read.
            if entry.state == TorrentState::GettingFileList {
                entry.start_when_read = true;
                self.store.update(entry)?;
                debug_log::write(
                    Area::Torrents,
                    format_args!("#{id} {} to start once read", shown_name(entry)),
                );
                drop(state);
                self.notify();
                return Ok(());
            }
            if entry.state != TorrentState::Ready {
                return Err(DownloadError::WrongState);
            }
            if !entry.files.iter().flatten().any(|file| file.picked) {
                return Err(DownloadError::NothingPicked);
            }
            let folder = match &entry.folder {
                Some(folder) => folder.clone(),
                None => {
                    let video = super::video_of(entry).ok_or(DownloadError::WrongState)?;
                    self.destination(&video, entry.rule_id.as_deref()).folder
                }
            };
            debug_log::write(
                Area::Torrents,
                format_args!("#{id} {} started, into {folder}", shown_name(entry)),
            );
            entry.download_folder = Some(folder);
            entry.start_when_read = false;
            entry.state = TorrentState::Waiting;
            entry.queued_at = Some(milliseconds_since_epoch());
            entry.problem = None;
            self.store.update(entry)?;
        }
        self.schedule();
        self.notify();
        Ok(())
    }

    /// Stop, for a torrent running or waiting in line: it's paused, keeping what it downloaded and its resume data, and
    /// frees its turn. Returns once its resume data is kept.
    pub fn stop(&self, id: i64) -> Result<(), DownloadError> {
        let running = lock(&self.state)
            .entries
            .iter()
            .any(|entry| entry.id == id && entry.state.is_running());
        // The engine's latest, since its counts start over once it's paused.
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
                TorrentState::Waiting => {
                    holds.remove(&id);
                }
                TorrentState::Checking | TorrentState::Downloading => {
                    if let Some(mut running) = live.remove(&id) {
                        if let Some(status) = &latest {
                            running.update(status, entry.wanted_bytes(), Instant::now());
                        }
                        entry.done = running.progress.done;
                        entry.downloaded = running.progress.downloaded;
                        entry.uploaded = running.progress.uploaded;
                    }
                    self.engine.pause(id);
                }
                _ => return Err(DownloadError::WrongState),
            }
            entry.state = TorrentState::Stopped;
            entry.queued_at = None;
            self.store.update(entry)?;
            debug_log::write(
                Area::Torrents,
                format_args!("#{id} {} stopped", shown_name(entry)),
            );
            state.resume_kept.remove(&id);
        }
        if running {
            self.keep_resume_data(&[id], false);
        }
        self.schedule();
        self.notify();
        Ok(())
    }

    /// Resume, for a torrent stopped: it goes back in line, and on from where it was, from what was kept when it
    /// stopped; its files are checked again only if they changed meanwhile.
    pub fn resume(&self, id: i64) -> Result<(), DownloadError> {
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
        self.schedule();
        self.notify();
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
            let running = entry.state.is_running();
            (entry, running, state.in_engine.contains(&id), trackers)
        };
        let bytes = if in_engine {
            self.engine.file_progress(id)
        } else {
            None
        };
        let finished = entry.state == TorrentState::Finished;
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

    /// How many torrents the engine runs now (checking or downloading): the close guard counts them as downloads.
    pub fn running_count(&self) -> usize {
        lock(&self.state)
            .entries
            .iter()
            .filter(|entry| entry.state.is_running())
            .count()
    }

    /// The app is closing: reads stop (to be read again at the next start), what each running torrent downloaded is
    /// kept (it comes back stopped), each one the engine has has its resume data kept, and the engine ends its session,
    /// telling the trackers. Nothing starts after it.
    pub fn shut_down(&self) {
        let running = self.running_count() > 0;
        let statuses = if running {
            self.engine.statuses()
        } else {
            Vec::new()
        };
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
            let Contents { entries, live, .. } = &mut *state;
            let now = Instant::now();
            for entry in entries.iter_mut().filter(|entry| entry.state.is_running()) {
                if let Some(running) = live.get_mut(&entry.id) {
                    if let Some(status) = statuses.iter().find(|status| status.id == entry.id) {
                        running.update(status, entry.wanted_bytes(), now);
                    }
                    entry.done = running.progress.done;
                    entry.downloaded = running.progress.downloaded;
                    entry.uploaded = running.progress.uploaded;
                }
                // Saved as running, which the next start reads as stopped.
                let _ = self.store.update(entry);
            }
            pausing = entries
                .iter()
                .filter(|entry| entry.state.is_running())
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

    /// Asks the engine how its torrents are, at `now`: their progress goes to the listener, a torrent complete
    /// finishes and leaves the engine, one stopped on an error or refused by its trackers needs attention, and the
    /// line moves on. The following thread calls it every second; tests call it with the time they want.
    pub fn tick(&self, now: Instant) {
        let busy = {
            let state = lock(&self.state);
            !state.closed && state.entries.iter().any(|entry| entry.state.is_running())
        };
        let statuses = if busy {
            self.engine.statuses()
        } else {
            Vec::new()
        };
        let mut changed = false;
        let mut finished = Vec::new();
        let mut keep_now = Vec::new();
        // Paused on an error or a refusal: what it has is kept for Try Again.
        let mut paused_now = Vec::new();
        let progress: Vec<TorrentProgress>;
        let due;
        {
            let mut state = lock(&self.state);
            if state.closed {
                return;
            }
            let Contents {
                entries,
                live,
                holds,
                files_changed,
                resume_kept,
                ..
            } = &mut *state;
            for status in &statuses {
                let Some(entry) = entries
                    .iter_mut()
                    .find(|entry| entry.id == status.id && entry.state.is_running())
                else {
                    continue;
                };
                let Some(running) = live.get_mut(&status.id) else {
                    continue;
                };
                let wanted = entry.wanted_bytes();
                running.update(status, wanted, now);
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
                if let Some(error) = &status.error {
                    // Paused with its error; Try Again starts it again.
                    self.engine.pause(entry.id);
                    paused_now.push(entry.id);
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
                                paused_now.push(entry.id);
                                entry.state = TorrentState::NeedsAttention;
                                entry.problem = Some(refused);
                            }
                        }
                        EnginePhase::Complete => {
                            // Seeding comes later: it stops once complete, and leaves the engine once its resume data
                            // is kept.
                            entry.state = TorrentState::Finished;
                            entry.finished_at = Some(seconds_since_epoch());
                            entry.done = wanted;
                            finished.push(entry.id);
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
                                (TorrentState::Finished, _) => format!(
                                    "finished, {} downloaded, {} uploaded",
                                    entry.downloaded, entry.uploaded
                                ),
                                (other, _) => format!("{other:?}"),
                            }
                        ),
                    );
                }
            }
            live.retain(|id, _| {
                entries
                    .iter()
                    .any(|entry| entry.id == *id && entry.state.is_running())
            });
            // Every minute, what each running torrent has: its resume data, and its counts.
            for entry in entries.iter().filter(|entry| entry.state.is_running()) {
                let kept_at = resume_kept.entry(entry.id).or_insert(now);
                if now.saturating_duration_since(*kept_at) >= RESUME_DATA_EVERY {
                    *kept_at = now;
                    keep_now.push(entry.id);
                    let _ = self.store.update(entry);
                }
            }
            resume_kept.retain(|id, _| {
                entries
                    .iter()
                    .any(|entry| entry.id == *id && entry.state.is_running())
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
        // A torrent finished leaves the engine once its resume data is kept, so seeding it later checks nothing.
        if !finished.is_empty() {
            self.keep_resume_data(&finished, false);
            for id in &finished {
                let _ = self.engine.remove(*id, false);
            }
            let mut state = lock(&self.state);
            for id in &finished {
                state.in_engine.remove(id);
            }
        }
        self.keep_resume_data(&paused_now, false);
        self.keep_resume_data(&keep_now, true);
        // Its history entry, then its archives.
        for id in finished {
            self.spawn_finishing(id);
        }
        if changed || due {
            // A torrent that finished or failed frees its turn.
            self.schedule();
        }
        if changed {
            self.notify();
        }
    }

    /// Starts the torrents waiting in line, oldest first, while fewer than `DOWNLOADS_AT_ONCE` run, each once its
    /// drive has room; one that hasn't waits (`Hold::NotEnoughRoom`), and the next one is tried. Then makes sure a
    /// thread follows the engine while anything runs or waits.
    pub(super) fn schedule(&self) {
        let waiting = {
            let state = lock(&self.state);
            !state.closed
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
            let running = state
                .entries
                .iter()
                .filter(|entry| entry.state.is_running())
                .count();
            let mut free = DOWNLOADS_AT_ONCE.saturating_sub(running);
            let mut line: Vec<(i64, i64)> = state
                .entries
                .iter()
                .filter(|entry| entry.state == TorrentState::Waiting)
                .map(|entry| (entry.queued_at.unwrap_or(0), entry.id))
                .collect();
            line.sort_unstable();
            let mut reserved = self.reserved(&state);
            let now_ms = milliseconds_since_epoch();
            let now = Instant::now();
            for (_, id) in line {
                if free == 0 {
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

    /// Starts a thread that follows the engine every `follow_every` while anything runs or waits, unless one does.
    fn follow(&self) {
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

    /// Gives the engine its settings, once, before it's first used: the port is picked then and kept.
    pub(super) fn prepare_engine(&self) {
        self.configured.call_once(|| {
            let port = self.kept_port();
            debug_log::write(
                Area::Torrents,
                format_args!("the engine listens on port {port}"),
            );
            self.engine.configure(&EngineSettings::starting(port));
        });
    }

    /// The engine's port as settings.json keeps it, picked now if it has none.
    fn kept_port(&self) -> u16 {
        if let Some(port) = self.settings.get().torrents.port {
            return port;
        }
        let picked = random_port();
        let _ = self.settings.update(|settings| {
            settings.torrents.port.get_or_insert(picked);
        });
        self.settings.get().torrents.port.unwrap_or(picked)
    }

    /// Looks at the waiting torrents' room again now, as the line does every 30 seconds.
    #[cfg(test)]
    pub(crate) fn check_room_again(&self) {
        self.schedule();
    }
}
