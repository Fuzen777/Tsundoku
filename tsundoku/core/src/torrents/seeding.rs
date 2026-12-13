//! Seeding: a torrent whose files are complete goes on sharing them with other peers until the stop rule of Settings →
//! Torrents ends it (a ratio or a time, whichever comes first; never; or not at all), then leaves the engine Finished.
//! libtorrent's own ratio and time limits only rank torrents in its queue and stop none, so the core keeps the count:
//! what it uploaded in all (`Entry::uploaded`) and how long it seeded (`Entry::seeding_ms`, counted only while it seeds),
//! both kept across restarts, its ratio being the first over the size of its files. A change of rule applies to the
//! torrents seeding now.
//!
//! Stop Seeding ends it by hand (Finished, with Resume Seeding); Resume Seeding seeds it again until its target, or
//! until stopped if its target is already behind it. A torrent seeding when the app closes seeds again at the next
//! start. One whose files went missing stops seeding and needs attention; Try Again checks them and seeds again. A seed
//! is started upload-only, so it never downloads what it lacks: it says so instead. Seeds don't count among the
//! torrents downloading at once, and the close question doesn't ask about them.

use std::time::{Duration, Instant};

use serde::Serialize;
use ts_rs::TS;

use super::downloading::Live;
use super::{Contents, EnginePhase, EngineStatus, Entry, TorrentState, Torrents, shown_name};
use crate::debug_log::{self, Area};
use crate::downloads::DownloadError;
use crate::settings::{SeedUntil, SeedingSettings};
use crate::sync::lock;

/// The most one look at a seed adds to its time seeding: should the PC sleep between two looks, that time isn't
/// counted.
const LONGEST_GAP: Duration = Duration::from_secs(10);

/// When a seeding torrent stops.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum SeedingTarget {
    /// Once it reaches this ratio (in hundredths: 100 for 1.00), or in this many seconds more, whichever comes first.
    RatioOrTime {
        ratio_hundredths: u32,
        #[ts(type = "number")]
        seconds_left: u64,
    },
    /// Once it's stopped by hand: Settings say so, or Resume Seeding was pressed once its target was behind it.
    UntilStopped,
}

/// What a seed's latest look means.
pub(super) enum Seeds {
    /// It goes on.
    On,
    /// Its target is reached: it stops.
    Done,
    /// Its files went missing or changed: the engine's error when it stopped on one, else none (it found pieces
    /// missing when it checked them).
    FilesMissing(Option<String>),
}

/// What the engine says of a seed at `now`: its time seeding counted, its target, and whether it goes on.
pub(super) fn follow(
    entry: &mut Entry,
    running: &mut Live,
    status: &EngineStatus,
    rule: &SeedingSettings,
    now: Instant,
) -> Seeds {
    if let Some(error) = &status.error {
        return Seeds::FilesMissing(Some(error.clone()));
    }
    count_seeding_time(entry, running, status, now);
    running.progress.seeded_seconds = entry.seeding_ms / 1000;
    running.progress.seeding_target = Some(target(entry, rule));
    match status.phase {
        EnginePhase::Complete if !entry.seed_past_target && reached(entry, rule) => Seeds::Done,
        // Checked again and something lacks: uploading only, it never fetches it.
        EnginePhase::Downloading if status.done < status.wanted => Seeds::FilesMissing(None),
        // Checking, starting, or complete and not written yet.
        _ => Seeds::On,
    }
}

/// Adds the time since the last look to a seed's time seeding, while the engine says it's complete, at most
/// `LONGEST_GAP` a look.
pub(super) fn count_seeding_time(
    entry: &mut Entry,
    running: &mut Live,
    status: &EngineStatus,
    now: Instant,
) {
    if status.phase != EnginePhase::Complete {
        running.seeding_seen = None;
        return;
    }
    if let Some(seen) = running.seeding_seen {
        let gap = now.saturating_duration_since(seen).min(LONGEST_GAP);
        entry.seeding_ms += u64::try_from(gap.as_millis()).unwrap_or(u64::MAX);
    }
    running.seeding_seen = Some(now);
}

/// Whether a torrent's stop rule is met: its ratio or its time reached, or seeding not wanted at all.
pub(super) fn reached(entry: &Entry, rule: &SeedingSettings) -> bool {
    match rule.until {
        SeedUntil::Stopped => false,
        SeedUntil::NotAtAll => true,
        SeedUntil::RatioOrTime => {
            let size = u128::from(entry.wanted_bytes());
            let ratio_reached = size > 0
                && u128::from(entry.uploaded) * 100 >= u128::from(rule.ratio_hundredths) * size;
            ratio_reached || entry.seeding_ms >= minutes_in_ms(rule.minutes)
        }
    }
}

/// When a seed stops, as its row says.
pub(super) fn target(entry: &Entry, rule: &SeedingSettings) -> SeedingTarget {
    match rule.until {
        SeedUntil::RatioOrTime if !entry.seed_past_target => SeedingTarget::RatioOrTime {
            ratio_hundredths: rule.ratio_hundredths,
            seconds_left: minutes_in_ms(rule.minutes).saturating_sub(entry.seeding_ms) / 1000,
        },
        _ => SeedingTarget::UntilStopped,
    }
}

fn minutes_in_ms(minutes: u32) -> u64 {
    u64::from(minutes) * 60_000
}

impl Torrents {
    /// Stop Seeding, for a torrent seeding: it stops sharing its files and leaves the engine, its resume data kept, and
    /// is Finished, with Resume Seeding. Returns once its resume data is kept.
    pub fn stop_seeding(&self, id: i64) -> Result<(), DownloadError> {
        if self.stop_seeding_batch(&[id])? == 0 {
            let state = lock(&self.state);
            if !state.entries.iter().any(|entry| entry.id == id) {
                return Err(DownloadError::NotFound);
            }
            return Err(DownloadError::WrongState);
        }
        Ok(())
    }

    /// Stops seeding across every seeding torrent in `ids`, keeping resume data in one batch and notifying once.
    pub fn stop_seeding_many(&self, ids: &[i64]) -> Result<usize, DownloadError> {
        self.stop_seeding_batch(&super::unique_ids(ids))
    }

    fn stop_seeding_batch(&self, ids: &[i64]) -> Result<usize, DownloadError> {
        if ids.is_empty() {
            return Ok(0);
        }
        let id_set: std::collections::HashSet<i64> = ids.iter().copied().collect();
        // The engine's latest, for what each torrent uploaded and how long it seeded until now.
        let statuses: std::collections::HashMap<i64, _> = self
            .engine
            .statuses()
            .into_iter()
            .filter(|status| id_set.contains(&status.id))
            .map(|status| (status.id, status))
            .collect();
        let health = self.settings.get().torrents.health;
        let stopped_ids: Vec<i64> = {
            let mut state = lock(&self.state);
            let Contents {
                entries,
                live,
                resume_kept,
                ..
            } = &mut *state;
            let now = Instant::now();
            let mut stopped = Vec::new();
            for entry in entries.iter_mut() {
                if !id_set.contains(&entry.id) || entry.state != TorrentState::Seeding {
                    continue;
                }
                let id = entry.id;
                if let Some(mut running) = live.remove(&id) {
                    if let Some(status) = statuses.get(&id) {
                        running.update(status, entry.wanted_bytes(), &health, now);
                        count_seeding_time(entry, &mut running, status, now);
                    }
                    entry.downloaded = running.progress.downloaded;
                    entry.uploaded = running.progress.uploaded;
                }
                resume_kept.remove(&id);
                self.engine.pause(id);
                entry.state = TorrentState::Finished;
                entry.seed_past_target = false;
                self.store.update(entry)?;
                debug_log::write(
                    Area::Torrents,
                    format_args!(
                        "#{id} {} stopped seeding by hand, {} uploaded in {} s",
                        shown_name(entry),
                        entry.uploaded,
                        entry.seeding_ms / 1000
                    ),
                );
                stopped.push(id);
            }
            stopped
        };
        if stopped_ids.is_empty() {
            return Ok(0);
        }
        self.keep_resume_data(&stopped_ids, false);
        for &id in &stopped_ids {
            let _ = self.engine.remove(id, false);
        }
        {
            let mut state = lock(&self.state);
            for id in &stopped_ids {
                state.in_engine.remove(id);
            }
        }
        self.notify();
        Ok(stopped_ids.len())
    }

    /// Resume Seeding, for a finished torrent whose files are in its folder: it seeds again until its target, or until
    /// stopped if its target is already behind it. A torrent that finished before seeding came has no resume data:
    /// the engine checks its files first.
    pub fn resume_seeding(&self, id: i64) -> Result<(), DownloadError> {
        self.seed(id, TorrentState::Finished)
    }

    /// Resumes seeding across every started Finished torrent in `ids`, skipping entries in another state.
    pub fn resume_seeding_many(&self, ids: &[i64]) -> Result<usize, DownloadError> {
        let mut updated = 0usize;
        for id in super::unique_ids(ids) {
            match self.seed_one(id, TorrentState::Finished, false) {
                Ok(()) => updated += 1,
                Err(DownloadError::WrongState | DownloadError::NotFound) => {}
                Err(error) => {
                    if updated > 0 {
                        self.follow();
                        self.notify();
                    }
                    return Err(error);
                }
            }
        }
        if updated > 0 {
            self.follow();
            self.notify();
        }
        Ok(updated)
    }

    /// Seeds a torrent that is `from` (Finished, or needing attention because its files went missing) again.
    pub(super) fn seed(&self, id: i64, from: TorrentState) -> Result<(), DownloadError> {
        self.seed_one(id, from, true)
    }

    pub(super) fn seed_one(
        &self,
        id: i64,
        from: TorrentState,
        finish: bool,
    ) -> Result<(), DownloadError> {
        // Outside the list's lock: the first time, the port is picked and saved.
        self.prepare_engine();
        let rule = self.settings.get().torrents.seeding;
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
            let entry = &mut state.entries[index];
            if entry.state != from
                || entry.download_folder.is_none()
                || entry.archives_cleaned
                || entry.cleanup_pending
            {
                return Err(DownloadError::WrongState);
            }
            entry.problem = None;
            entry.seed_past_target = reached(entry, &rule);
            debug_log::write(
                Area::Torrents,
                format_args!(
                    "#{id} {} seeds again{}",
                    shown_name(entry),
                    if entry.seed_past_target {
                        ", until stopped: its target is behind it"
                    } else {
                        ""
                    }
                ),
            );
            // What changed before is behind it: the engine says again if its files still differ.
            state.files_changed.remove(&id);
            self.start_seeding(&mut state, index, &rule, Instant::now());
        }
        if finish {
            self.follow();
            self.notify();
        }
        Ok(())
    }

    /// At the start: the torrents seeding when the app closed seed again, so the engine starts with the app. Not while
    /// Pause Everything paused seeding: they wait, Seeding, until it's resumed.
    pub(super) fn seed_again(&self) {
        let any = {
            let state = lock(&self.state);
            !state.paused.seeding
                && state
                    .entries
                    .iter()
                    .any(|entry| entry.state == TorrentState::Seeding)
        };
        if !any {
            return;
        }
        self.prepare_engine();
        let rule = self.settings.get().torrents.seeding;
        {
            let mut state = lock(&self.state);
            let now = Instant::now();
            let seeds: Vec<usize> = state
                .entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| entry.state == TorrentState::Seeding)
                .map(|(index, _)| index)
                .collect();
            for index in seeds {
                debug_log::write(
                    Area::Torrents,
                    format_args!(
                        "#{} {} seeds again, as it did when the app closed",
                        state.entries[index].id,
                        shown_name(&state.entries[index])
                    ),
                );
                self.start_seeding(&mut state, index, &rule, now);
            }
        }
        self.follow();
    }

    /// Hands a torrent whose files are complete to the engine to seed, uploading only, from its resume data (so its
    /// files aren't checked again unless they changed). One the engine has, paused, is taken out first. While Pause
    /// Everything paused seeding, it's only Seeding, out of the engine, until seeding is resumed (`resume_seeds`).
    pub(super) fn start_seeding(
        &self,
        state: &mut Contents,
        index: usize,
        rule: &SeedingSettings,
        now: Instant,
    ) {
        let id = state.entries[index].id;
        if state.in_engine.remove(&id) {
            let _ = self.engine.remove(id, false);
        }
        if state.paused.seeding {
            state.live.remove(&id);
            let entry = &mut state.entries[index];
            entry.state = TorrentState::Seeding;
            let _ = self.store.update(entry);
            debug_log::write(
                Area::Torrents,
                format_args!("#{id} {} seeds once seeding is resumed", shown_name(entry)),
            );
            return;
        }
        let started = self.job_for(&state.entries[index]).and_then(|mut job| {
            job.upload_only = true;
            self.engine.start(&job)
        });
        let entry = &mut state.entries[index];
        match started {
            Ok(()) => {
                entry.state = TorrentState::Seeding;
                let mut live = Live::new(entry, now);
                live.start_seeding(entry, rule, now);
                let _ = self.store.update(entry);
                state.in_engine.insert(id);
                state.live.insert(id, live);
                state.resume_kept.insert(id, now);
            }
            Err(problem) => {
                debug_log::write(
                    Area::Torrents,
                    format_args!("#{id} {} couldn't seed: {problem}", shown_name(entry)),
                );
                entry.state = TorrentState::NeedsAttention;
                entry.problem = Some(problem);
                let _ = self.store.update(entry);
            }
        }
    }
}
