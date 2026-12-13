//! A started torrent's folder or rule changed (Choose Folder…, Apply a Rule…, Use the Usual Folder, Use the Matching
//! Rules): its files move there from the app, as a complete one's move out of Unfinished Torrents (`moving`). One
//! downloading apart only changes where it moves once complete. Any other (downloading straight into its folder,
//! paused, seeding, finished) leaves the engine, its resume data kept, and its files move: renamed on the same drive,
//! copied under a temporary name to another. The whole folder of a torrent of several files goes, what was unpacked in
//! it too. Then it goes back to where it was: in line, paused, seeding (unless its new rule says not to seed), or
//! Finished, and its history entry follows its files. A name already taken where they go stops it before anything
//! moves.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use super::moving::{COPYING_SUFFIX, MoveJob, inside, path_key, within};
use super::{
    Entry, TorrentError, TorrentState, Torrents, find, milliseconds_since_epoch, shown_name,
};
use crate::debug_log::{self, Area};
use crate::downloads::DownloadError;
use crate::settings::SeedingSettings;
use crate::sync::lock;

/// How many files a torrent's folder may hold besides its own for them to go along: past that, it's someone else's
/// folder, not what was unpacked from it.
const EXTRAS_AT_MOST: usize = 10_000;

/// The folder a torrent of several files keeps them in, inside its own: the first part of every file's path, when they
/// share one. `None` for a torrent of one file.
pub(super) fn top_folder(entry: &Entry) -> Option<String> {
    let mut top: Option<&str> = None;
    for file in entry.files.as_ref()? {
        let mut parts = file.path.split('/').filter(|part| !part.is_empty());
        let first = parts.next()?;
        // A file at the top: there's no folder of its own.
        parts.next()?;
        match top {
            None => top = Some(first),
            Some(known) if known.eq_ignore_ascii_case(first) => {}
            Some(_) => return None,
        }
    }
    top.map(str::to_owned)
}

/// What a torrent's files take in its folder, which moves with them: its own folder, else its one file. `None` when it
/// has neither.
fn moved_part(entry: &Entry) -> Option<String> {
    top_folder(entry).or_else(|| match entry.files.as_deref()? {
        [file] => Some(file.path.clone()),
        _ => None,
    })
}

/// The files in a torrent's own folder that aren't its own (what was unpacked there), with their sizes: their paths as
/// a torrent's, "/" between their parts. None when there are more than `EXTRAS_AT_MOST`.
pub(super) fn extras_in(job: &MoveJob, top: &str) -> Vec<(String, u64)> {
    let own: HashSet<String> = job
        .files
        .iter()
        .map(|(path, _)| path.to_lowercase())
        .collect();
    let mut extras = Vec::new();
    let mut folders = vec![(inside(&job.from, top), top.to_owned())];
    while let Some((folder, path)) = folders.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            let inner = format!("{path}/{name}");
            if kind.is_dir() {
                folders.push((entry.path(), inner));
            } else if kind.is_file()
                && !own.contains(&inner.to_lowercase())
                && !name.ends_with(COPYING_SUFFIX)
            {
                let size = entry.metadata().map(|metadata| metadata.len()).unwrap_or(0);
                extras.push((inner, size));
                if extras.len() > EXTRAS_AT_MOST {
                    return Vec::new();
                }
            }
        }
    }
    extras.sort();
    extras
}

/// How a torrent whose folder changed came out of its move.
pub(super) struct Relocated {
    pub(super) seeds: bool,
    history_id: Option<i64>,
    moved_part: Option<String>,
    waiting: bool,
}

impl Torrents {
    /// Changes a torrent's folder or rule (`change` sets them): before Start, only saved. Started, its files follow:
    /// see the module.
    pub(super) fn change_placement(
        &self,
        id: i64,
        change: impl FnOnce(&mut Entry),
    ) -> Result<(), DownloadError> {
        self.change_placement_one(id, change, true)
    }

    /// Changes placement (`folder` or `rule_id`) across multiple torrents in order, skipping missing or ineligible
    /// entries (`WrongState`) and notifying/scheduling once at the end. Returns how many entries changed.
    pub(super) fn change_placements(
        &self,
        ids: &[i64],
        change: impl Fn(&mut Entry),
    ) -> Result<usize, DownloadError> {
        let mut updated = 0usize;
        for id in super::unique_ids(ids) {
            let eligible = {
                let state = lock(&self.state);
                if state.closed {
                    return Err(DownloadError::WrongState);
                }
                let busy = is_relocation_busy(&state, id);
                state
                    .entries
                    .iter()
                    .find(|entry| entry.id == id)
                    .is_some_and(|entry| can_change_placement(entry, busy))
            };
            if !eligible {
                continue;
            }
            match self.change_placement_one(id, &change, false) {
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

    fn change_placement_one(
        &self,
        id: i64,
        change: impl FnOnce(&mut Entry),
        finish: bool,
    ) -> Result<(), DownloadError> {
        let (from, to, top, part, before, folder, rule_id) = {
            let mut state = lock(&self.state);
            if state.closed {
                return Err(DownloadError::WrongState);
            }
            let busy = is_relocation_busy(&state, id);
            let index = state
                .entries
                .iter()
                .position(|entry| entry.id == id)
                .ok_or(DownloadError::NotFound)?;
            let entry = &state.entries[index];
            if !can_change_placement(entry, busy) {
                return Err(DownloadError::WrongState);
            }
            let Some(from) = entry.download_folder.clone() else {
                let entry = &mut state.entries[index];
                change(entry);
                self.store.update(entry)?;
                drop(state);
                if finish {
                    self.notify();
                }
                return Ok(());
            };
            let mut changed = entry.clone();
            change(&mut changed);
            let to = self.wanted_folder(&changed)?;
            if entry.move_to.is_some() {
                // Downloading apart: only where it moves once complete changes.
                let entry = &mut state.entries[index];
                debug_log::write(
                    Area::Torrents,
                    format_args!(
                        "#{id} {}: it moves into {to} once complete",
                        shown_name(entry)
                    ),
                );
                entry.folder = changed.folder;
                entry.rule_id = changed.rule_id;
                entry.move_to = Some(to);
                self.store.update(entry)?;
                drop(state);
                if finish {
                    self.notify();
                }
                return Ok(());
            }
            if path_key(Path::new(&from)) == path_key(Path::new(&to)) {
                let entry = &mut state.entries[index];
                entry.folder = changed.folder;
                entry.rule_id = changed.rule_id;
                self.store.update(entry)?;
                drop(state);
                if finish {
                    self.notify();
                }
                return Ok(());
            }
            (
                PathBuf::from(from),
                PathBuf::from(to),
                top_folder(entry),
                moved_part(entry),
                entry.state,
                changed.folder,
                changed.rule_id,
            )
        };
        // On the disk, outside the lock: nothing moves into its own folder, nor over a name already there.
        if let Some(top) = &top
            && within(&to, &inside(&from, top))
        {
            return Err(DownloadError::Torrent {
                error: TorrentError::InsideItself {
                    folder: to.display().to_string(),
                },
            });
        }
        if let Some(part) = &part {
            let target = inside(&to, part);
            if target.exists() {
                return Err(DownloadError::Torrent {
                    error: TorrentError::NameTaken {
                        path: target.display().to_string(),
                    },
                });
            }
        }
        let in_engine;
        {
            let mut state = lock(&self.state);
            if state.closed || state.moving.contains_key(&id) || state.restarting.contains(&id) {
                return Err(DownloadError::WrongState);
            }
            let super::Contents {
                entries,
                live,
                in_engine: engine_has,
                holds,
                resume_kept,
                present_files,
                ..
            } = &mut *state;
            let entry = find(entries, id)?;
            let unchanged = entry.state == before
                && entry.move_to.is_none()
                && entry
                    .download_folder
                    .as_deref()
                    .is_some_and(|folder| Path::new(folder) == from);
            if !unchanged {
                return Err(DownloadError::WrongState);
            }
            let mut moving = entry.clone();
            if let Some(running) = live.get(&id) {
                moving.downloaded = running.progress.downloaded;
                moving.uploaded = running.progress.uploaded;
            }
            moving.folder = folder;
            moving.rule_id = rule_id;
            moving.move_to = Some(to.display().to_string());
            moving.moving_then = Some(match before {
                TorrentState::Checking | TorrentState::Downloading | TorrentState::Waiting => {
                    TorrentState::Waiting
                }
                other => other,
            });
            moving.state = TorrentState::Moving;
            moving.queued_at = None;
            moving.seed_past_target = false;
            self.store.update(&moving)?;
            debug_log::write(
                Area::Torrents,
                format_args!(
                    "#{id} {}: its folder changed while {before:?}, so its files move to {}",
                    shown_name(&moving),
                    to.display()
                ),
            );
            *entry = moving;
            live.remove(&id);
            holds.remove(&id);
            resume_kept.remove(&id);
            present_files.remove(&id);
            in_engine = engine_has.contains(&id);
            if in_engine {
                self.engine.pause(id);
            }
        }
        if in_engine {
            // Its resume data kept, so it goes on, or seeds again, from what it has, without its files checked.
            self.keep_resume_data(&[id], false);
            let _ = self.engine.remove(id, false);
            lock(&self.state).in_engine.remove(&id);
        }
        self.spawn_move(id);
        if finish {
            // A torrent downloading frees its turn.
            self.schedule();
            self.notify();
        }
        Ok(())
    }

    /// A torrent whose folder changed is in its new one: it goes back to where it was (`Entry::moving_then`), a seed
    /// seeding again unless its rules now say not to. Under the list's lock, so the rest (its history entry, the line)
    /// is left to `after_relocating`.
    pub(super) fn relocated(
        &self,
        state: &mut super::Contents,
        id: i64,
        to: &Path,
        rule: &SeedingSettings,
    ) -> Relocated {
        let Some(index) = state.entries.iter().position(|entry| entry.id == id) else {
            return Relocated {
                seeds: false,
                history_id: None,
                moved_part: None,
                waiting: false,
            };
        };
        let entry = &mut state.entries[index];
        let then = entry.moving_then.take().unwrap_or(TorrentState::Stopped);
        entry.download_folder = Some(to.display().to_string());
        entry.move_to = None;
        let seeds = then == TorrentState::Seeding && self.seeds_once_complete(entry, rule);
        let outcome = Relocated {
            seeds,
            history_id: entry.history_id,
            moved_part: moved_part(entry),
            waiting: then == TorrentState::Waiting,
        };
        debug_log::write(
            Area::Torrents,
            format_args!(
                "#{id} {} moved into {}{}",
                shown_name(entry),
                to.display(),
                match then {
                    TorrentState::Seeding if seeds => ", it seeds from there",
                    TorrentState::Seeding => ", Finished: its rules say not to seed",
                    TorrentState::Waiting => ", back in line",
                    _ => "",
                }
            ),
        );
        if seeds {
            self.start_seeding(state, index, rule, Instant::now());
            return outcome;
        }
        entry.state = match then {
            TorrentState::Seeding => TorrentState::Finished,
            other => other,
        };
        if then == TorrentState::Waiting {
            entry.queued_at = Some(milliseconds_since_epoch());
        }
        let _ = self.store.update(entry);
        outcome
    }

    /// After `relocated`, outside the list's lock: the history entry follows its files, and one back in line may start.
    pub(super) fn after_relocating(&self, id: i64, relocated: &Relocated, from: &Path, to: &Path) {
        self.history_follows(
            id,
            relocated.history_id,
            relocated.moved_part.as_deref(),
            from,
            to,
        );
        if relocated.waiting {
            self.schedule();
        }
    }

    /// The history entry of a torrent whose files are now in `to` rather than `from` follows them: those of its own
    /// folder, or its one file, only (what else the history has in `from` stays as it is).
    pub(super) fn history_follows(
        &self,
        id: i64,
        history_id: Option<i64>,
        part: Option<&str>,
        from: &Path,
        to: &Path,
    ) {
        let Some(history_id) = history_id else {
            return;
        };
        let (from, to) = match part {
            Some(part) => (inside(from, part), inside(to, part)),
            None => (from.to_path_buf(), to.to_path_buf()),
        };
        if let Err(error) = self.history.files_moved(history_id, &from, &to) {
            debug_log::write(
                Area::Torrents,
                format_args!("#{id}: its history entry couldn't follow its files: {error}"),
            );
        }
    }

    /// The folder of a torrent found by Locate Files… as `history_follows` needs it: its own folder, or its one file.
    pub(super) fn moved_part_of(&self, id: i64) -> Option<String> {
        lock(&self.state)
            .entries
            .iter()
            .find(|entry| entry.id == id)
            .and_then(moved_part)
    }
}

fn is_relocation_busy(state: &super::Contents, id: i64) -> bool {
    state.restarting.contains(&id)
        || state.moving.contains_key(&id)
        || state.finishing.contains_key(&id)
        || state.unpacking.contains(&id)
}

/// Whether a torrent's folder or rule can currently be changed (before or after starting).
pub(super) fn can_change_placement(entry: &Entry, busy: bool) -> bool {
    if busy {
        return false;
    }
    if entry.download_folder.is_none() {
        !matches!(entry.problem, Some(TorrentError::NotATorrentFile { .. }))
    } else {
        movable(entry)
    }
}

/// Whether a started torrent's files can move to another folder now: not while they move already, nor once they're
/// missing (Locate Files… then), nor while a move of them failed.
fn movable(entry: &Entry) -> bool {
    match entry.state {
        TorrentState::GettingFileList
        | TorrentState::Ready
        | TorrentState::Moving
        | TorrentState::FilesMissing => false,
        TorrentState::NeedsAttention => {
            entry.moving_then.is_none()
                && !matches!(
                    entry.problem,
                    Some(
                        TorrentError::FilesGone { .. }
                            | TorrentError::FilesMissing { .. }
                            | TorrentError::MoveFailed { .. }
                    )
                )
        }
        _ => true,
    }
}
