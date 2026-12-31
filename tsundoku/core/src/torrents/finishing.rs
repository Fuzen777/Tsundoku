//! Finishing a torrent, once every file picked is downloaded, whether it seeds or not: its history entry, as a shared
//! folder's (its files picked
//! with their full paths, and their paths in the torrent, which Downloaded Before and the ticks of a torrent added again
//! go by), then its archives unpacked beside them as Settings → Archives or a rule says, and kept whatever Settings
//! says, since seeding needs every file where the engine wrote it. It runs on a thread of its own; one that finished
//! while the app closed without its entry gets it at the next start.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::MutexGuard;
use std::thread;

use super::{
    Contents, Entry, TorrentState, Torrents, find, moving, seconds_since_epoch, shown_name,
    video_of,
};
use crate::cancel::CancelToken;
use crate::debug_log::{self, Area};
use crate::downloads::DownloadError;
use crate::history::{NewDownload, RuleDetails, SavedFile};
use crate::metadata::VideoInfo;
use crate::passwords::Password;
use crate::rules::{self, RuleSubject};
use crate::settings::{AfterUnpacking, UnpackPlace};
use crate::sync::lock;
use crate::unpack::{self, Completeness, Request, UnpackError};

/// Where a torrent's archives are unpacked first, in its folder, before what they hold goes beside them.
const WORK_FOLDER: &str = ".tsundoku-unpacking";

/// Per-torrent unpacking work directory so concurrent torrents unpacking into the same folder never share one.
fn work_folder(base: &Path, id: i64) -> PathBuf {
    base.join(format!("{WORK_FOLDER}-{id}"))
}

/// `(torrent_relative_path, disk_path, size_bytes)` recorded for History.
type RecordedFile = (String, PathBuf, u64);

/// A torrent being finished on a thread of its own.
#[derive(Default)]
pub(super) struct Finishing {
    /// Stops it: the app is closing, or the torrent was restarted.
    pub(super) cancel: CancelToken,
    /// Restart sent the torrent back in line meanwhile: what this thread finishes is gone, and the torrent may be
    /// complete again before the thread ends.
    restarted: bool,
}

impl Finishing {
    /// The torrent starts from zero: its archives stop unpacking.
    pub(super) fn restart(&mut self) {
        self.restarted = true;
        self.cancel.cancel();
    }
}

impl Torrents {
    /// Whether every picked file in `entry` belongs to complete supported archive sets and auto-extract is on for
    /// it (either via a rule or Settings → Archives).
    pub(super) fn is_pure_archive_unpacking(&self, entry: &Entry) -> bool {
        let Some(files) = entry.files.as_deref() else {
            return false;
        };
        let Some(video) = video_of(entry) else {
            return false;
        };
        let picked: Vec<&str> = files
            .iter()
            .filter(|file| file.picked)
            .map(|file| file.path.as_str())
            .collect();
        unpack::paths_are_pure_archives(&picked)
            && self.unpack_place(&entry.rule_id, &video).is_some()
    }

    /// Finishes a torrent on a thread of its own: its history entry and its archives.
    pub(super) fn spawn_finishing(&self, id: i64) {
        {
            let mut state = lock(&self.state);
            // One restarted, then complete again before its thread ended, is finished by that thread
            // (`finishing_ended`).
            if state.closed || state.finishing.contains_key(&id) {
                return;
            }
            state.finishing.insert(id, Finishing::default());
        }
        let me = self.me.clone();
        let spawned = thread::Builder::new()
            .name("torrent-finishing".to_owned())
            .spawn(move || {
                if let Some(torrents) = me.upgrade() {
                    torrents.finish_until_done(id);
                }
            });
        if spawned.is_err() {
            lock(&self.state).finishing.remove(&id);
        }
    }

    /// Finishes the torrent, and again when it was restarted and is complete again meanwhile.
    pub(super) fn finish_until_done(&self, id: i64) {
        loop {
            let Some((cancel, restarted)) = lock(&self.state)
                .finishing
                .get(&id)
                .map(|finishing| (finishing.cancel.clone(), finishing.restarted))
            else {
                return;
            };
            // Restarted before this began: there's nothing left to finish of it.
            if !restarted {
                self.finish(id, &cancel);
            }
            if self.finishing_ended(id) {
                break;
            }
        }
        self.notify();
    }

    /// Whether the thread finishing the torrent is done with it, and then no longer has it. It isn't when the torrent
    /// was restarted and is complete again already: that one still needs its history entry, and nothing else would make
    /// it.
    fn finishing_ended(&self, id: i64) -> bool {
        let mut state = lock(&self.state);
        let complete_again = !state.closed
            && state
                .finishing
                .get(&id)
                .is_some_and(|finishing| finishing.restarted)
            && state.entries.iter().any(|entry| {
                entry.id == id && is_finished(entry.state) && entry.history_id.is_none()
            });
        if complete_again {
            state.finishing.insert(id, Finishing::default());
            return false;
        }
        state.finishing.remove(&id);
        self.spawn_cleanup(state, id);
        true
    }

    /// Records a finished torrent in the history, unless it is already, then unpacks its archives when Settings →
    /// Archives or a rule says to. Pure-archive split torrents (`extracted_to.is_some()`) unpack into `extracted_to`
    /// first and record the extracted files in History while preserving `share_paths` for duplicate checks.
    fn finish(&self, id: i64, cancel: &CancelToken) {
        let Some(entry) = lock(&self.state)
            .entries
            .iter()
            .find(|entry| entry.id == id && is_finished(entry.state))
            .cloned()
        else {
            return;
        };
        if entry.history_id.is_some() {
            return;
        }
        let (Some(video), Some(folder)) = (video_of(&entry), entry.download_folder.clone()) else {
            return;
        };
        let folder = PathBuf::from(folder);
        let picked: Vec<(String, PathBuf, u64)> = entry
            .files
            .iter()
            .flatten()
            .filter(|file| file.picked)
            .map(|file| (file.path.clone(), inside(&folder, &file.path), file.size))
            .collect();
        let Some(first) = picked.first() else {
            return;
        };
        let share_paths: Vec<String> = picked.iter().map(|(path, _, _)| path.clone()).collect();
        let place = self.unpack_place(&entry.rule_id, &video);

        if let Some(target_raw) = entry.extracted_to.clone()
            && let Some(place) = place
        {
            let target = PathBuf::from(&target_raw);
            let files: Vec<PathBuf> = picked.iter().map(|(_, path, _)| path.clone()).collect();
            lock(&self.state).unpacking.insert(id);
            self.notify();
            let work_folder = work_folder(&target, id);
            let (unpacked_files, problem, cancelled) =
                self.unpack_archives(&video, &files, Some(&target), &work_folder, place, cancel);
            {
                let mut state = lock(&self.state);
                state.unpacking.remove(&id);
                if cancelled {
                    return;
                }
                if let Some(problem) = &problem {
                    let still_finished = state
                        .entries
                        .iter()
                        .any(|item| item.id == id && is_finished(item.state));
                    if still_finished {
                        state.unpack_problems.insert(id, problem.clone());
                    }
                    if let Ok(kept) = find(&mut state.entries, id)
                        && is_finished(kept.state)
                    {
                        kept.archives_unpacked = false;
                        kept.cleanup_pending = false;
                        let _ = self.store.update(kept);
                    }
                }
            }
            if problem.is_some() {
                // Keep raw archives intact and fall back to recording the torrent files in History.
                self.record_history(&entry, &video, first, &picked, share_paths, None);
                self.notify();
                return;
            }
            let top_names = top_names_under(&target, &unpacked_files);
            let extracted_entries: Vec<RecordedFile> = unpacked_files
                .iter()
                .map(|path| {
                    let size = fs::metadata(path).map_or(0, |meta| meta.len());
                    (String::new(), path.clone(), size)
                })
                .collect();
            let (recorded_first, recorded_files): (&RecordedFile, &[RecordedFile]) =
                if let Some(first_unpacked) = extracted_entries.first() {
                    (first_unpacked, &extracted_entries)
                } else {
                    (first, &picked)
                };
            self.record_history(
                &entry,
                &video,
                recorded_first,
                recorded_files,
                share_paths,
                Some(top_names),
            );
            self.notify();
            return;
        }

        // Standard (non-split) torrent, or split torrent whose rule/settings turned unpacking off before finish:
        // never delete its archives in cleanup.
        if entry.extracted_to.is_some() && entry.cleanup_pending {
            let mut state = lock(&self.state);
            if let Ok(kept) = find(&mut state.entries, id) {
                kept.cleanup_pending = false;
                let _ = self.store.update(kept);
            }
        }
        if !self.record_history(&entry, &video, first, &picked, share_paths, None) {
            return;
        }
        self.notify();

        let Some(place) = place else {
            return;
        };
        let files: Vec<PathBuf> = picked.into_iter().map(|(_, path, _)| path).collect();
        lock(&self.state).unpacking.insert(id);
        self.notify();
        let work_folder = work_folder(&folder, id);
        let (_, problem, cancelled) =
            self.unpack_archives(&video, &files, None, &work_folder, place, cancel);
        if !cancelled {
            let mut state = lock(&self.state);
            state.unpacking.remove(&id);
            let still_finished = state
                .entries
                .iter()
                .any(|entry| entry.id == id && is_finished(entry.state));
            if let Some(problem) = problem
                && still_finished
            {
                state.unpack_problems.insert(id, problem);
            }
        } else {
            lock(&self.state).unpacking.remove(&id);
        }
        self.notify();
    }

    /// Records the finished torrent in History and marks it recorded (plus `extracted_paths` when unpacked into a
    /// destination folder). Returns `true` when History recorded the entry.
    fn record_history(
        &self,
        entry: &Entry,
        video: &VideoInfo,
        first: &RecordedFile,
        recorded: &[RecordedFile],
        share_paths: Vec<String>,
        extracted_paths: Option<Vec<String>>,
    ) -> bool {
        let id = entry.id;
        let download = NewDownload {
            preset: String::new(),
            file_path: first.1.display().to_string(),
            files: recorded
                .iter()
                .map(|(_, path, size)| SavedFile {
                    path: path.display().to_string(),
                    size: i64::try_from(*size).ok(),
                })
                .collect(),
            file_size: i64::try_from(recorded.iter().map(|(_, _, size)| size).sum::<u64>()).ok(),
            format: None,
            downloaded_at: entry.finished_at.unwrap_or_else(seconds_since_epoch),
            origin: crate::history::HistoryOrigin::Torrent,
            kind: rules::download_kind(video, None),
            share_paths,
            rule_details: RuleDetails::of(video, None),
        };
        match self.history.record(video, &download) {
            Ok(history_id) => {
                let mut state = lock(&self.state);
                // Unless Restart sent it back in line meanwhile, even if it's complete again: that one's entry is its
                // own.
                let restarted = state
                    .finishing
                    .get(&id)
                    .is_some_and(|finishing| finishing.restarted);
                if !restarted
                    && let Ok(kept) = find(&mut state.entries, id)
                    && is_finished(kept.state)
                {
                    kept.history_id = Some(history_id);
                    if let Some(paths) = extracted_paths {
                        kept.archives_unpacked = true;
                        kept.extracted_paths = paths;
                    }
                    let _ = self.store.update(kept);
                }
                debug_log::write(
                    Area::Torrents,
                    format_args!(
                        "#{id} {} in the history, download #{history_id}",
                        shown_name(entry)
                    ),
                );
                true
            }
            Err(error) => {
                debug_log::write(
                    Area::Torrents,
                    format_args!(
                        "#{id} {} couldn't go in the history: {error}",
                        shown_name(entry)
                    ),
                );
                false
            }
        }
    }

    /// Disposes of a finished pure-archive torrent's raw seeding archive(s) on a background thread once both
    /// `archives_unpacked` and `cleanup_pending` are set and the torrent is out of the engine.
    pub(super) fn maybe_spawn_cleanup(&self, id: i64) {
        self.spawn_cleanup(lock(&self.state), id);
    }

    /// Checks and starts the cleanup under the lock it's given, so that a torrent whose finishing just ended goes from
    /// `finishing` to `cleaning` without a gap where it's in neither.
    fn spawn_cleanup(&self, mut state: MutexGuard<'_, Contents>, id: i64) {
        if state.closed
            || state.cleaning.contains_key(&id)
            || state.finishing.contains_key(&id)
            || state.unpacking.contains(&id)
            || state.in_engine.contains(&id)
        {
            return;
        }
        let Some(entry) = state.entries.iter_mut().find(|entry| entry.id == id) else {
            return;
        };
        if entry.state != TorrentState::Finished
            || entry.extracted_to.is_none()
            || !entry.archives_unpacked
            || !entry.cleanup_pending
            || entry.archives_cleaned
            || entry.download_folder.is_none()
        {
            return;
        }
        let after = self.settings.get().torrents.after_seeding_archives;
        if after == AfterUnpacking::Keep {
            entry.cleanup_pending = false;
            let _ = self.store.update(entry);
            return;
        }
        let cancel = CancelToken::new();
        state.cleaning.insert(id, cancel.clone());
        drop(state);
        let me = self.me.clone();
        let spawned = thread::Builder::new()
            .name("torrent-cleanup".to_owned())
            .spawn(move || {
                if let Some(torrents) = me.upgrade() {
                    torrents.cleanup_archives(id, after, &cancel);
                    lock(&torrents.state).cleaning.remove(&id);
                }
            });
        if spawned.is_err() {
            lock(&self.state).cleaning.remove(&id);
        }
    }

    fn cleanup_archives(&self, id: i64, after: AfterUnpacking, cancel: &CancelToken) {
        let prepared = {
            let state = lock(&self.state);
            if state.closed || state.in_engine.contains(&id) {
                return;
            }
            state
                .entries
                .iter()
                .find(|entry| entry.id == id)
                .filter(|entry| {
                    entry.state == TorrentState::Finished
                        && entry.extracted_to.is_some()
                        && entry.archives_unpacked
                        && entry.cleanup_pending
                        && !entry.archives_cleaned
                })
                .and_then(|entry| {
                    let folder = PathBuf::from(entry.download_folder.as_deref()?);
                    let files: Vec<String> = entry
                        .files
                        .iter()
                        .flatten()
                        .filter(|file| file.picked)
                        .map(|file| file.path.clone())
                        .collect();
                    let part_files = moving::part_file_names(entry);
                    let hash = entry.hash().map(str::to_owned);
                    let name = shown_name(entry).to_owned();
                    Some((folder, files, part_files, hash, name))
                })
        };
        let Some((folder, files, part_files, hash, name)) = prepared else {
            return;
        };

        let mut all_removed = true;
        for rel in &files {
            if cancel.is_cancelled() {
                return;
            }
            let path = inside(&folder, rel);
            if path.exists() {
                let outcome = moving::retrying(cancel, || {
                    let result = match after {
                        AfterUnpacking::Keep => Ok(()),
                        AfterUnpacking::RecycleBin => self.recycle_bin.recycle(&path),
                        AfterUnpacking::Delete => fs::remove_file(&path),
                    };
                    match result {
                        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                        other => other,
                    }
                });
                match outcome {
                    Ok(()) => {}
                    Err(moving::Retried::Cancelled) => return,
                    Err(moving::Retried::Failed(error)) => {
                        debug_log::write(
                            Area::Torrents,
                            format_args!(
                                "#{id} {name}: couldn't remove seeding archive {}: {error}",
                                path.display()
                            ),
                        );
                        all_removed = false;
                        continue;
                    }
                }
            }
            moving::remove_empty_folders(&path, &folder);
        }

        for part in &part_files {
            let part_path = folder.join(part);
            if part_path.exists() {
                let _ = moving::retrying(cancel, || fs::remove_file(&part_path));
            }
        }

        if all_removed && let Some(hash) = hash.as_deref() {
            self.store.forget_resume_data(hash);
        }

        {
            let mut state = lock(&self.state);
            let Ok(entry) = find(&mut state.entries, id) else {
                return;
            };
            if entry.state != TorrentState::Finished || !entry.cleanup_pending {
                return;
            }
            entry.cleanup_pending = false;
            if all_removed {
                entry.archives_cleaned = true;
                debug_log::write(
                    Area::Torrents,
                    format_args!(
                        "#{id} {name}: seeding archive{} removed ({after:?})",
                        if files.len() == 1 { "" } else { "s" }
                    ),
                );
            }
            let _ = self.store.update(entry);
        }
        self.notify();
    }

    /// Where a torrent's archives are unpacked, as for a download: the rule's choice (the rule picked for it first),
    /// else Settings → Archives' when it's on; `None` when they aren't.
    pub(super) fn unpack_place(
        &self,
        rule_id: &Option<String>,
        video: &VideoInfo,
    ) -> Option<UnpackPlace> {
        let settings = self.settings.get();
        let decided = rules::unpacking_rule(
            &settings.rules.list,
            &RuleSubject {
                video,
                preset: None,
                file_types: &settings.file_types,
                known_size: None,
            },
            rule_id.as_deref(),
        )
        .map(|decided| decided.unpacking);
        match decided {
            Some(unpacking) => unpacking.place(),
            None => settings
                .downloads
                .unpack
                .enabled
                .then_some(settings.downloads.unpack.place),
        }
    }

    /// Unpacks the archives among a finished torrent's files into `target_folder` (or beside them when `None`),
    /// keeping the archives, with the passwords Tsundoku knows; one whose parts aren't all there, or of a kind Tsundoku
    /// doesn't read, is left as it is. Returns `(extracted_files, first_problem, cancelled)`.
    fn unpack_archives(
        &self,
        video: &VideoInfo,
        files: &[PathBuf],
        target_folder: Option<&Path>,
        work_folder: &Path,
        place: UnpackPlace,
        cancel: &CancelToken,
    ) -> (Vec<PathBuf>, Option<DownloadError>, bool) {
        let present: Vec<PathBuf> = files.iter().filter(|file| file.exists()).cloned().collect();
        let tried = self.passwords.for_archive(&video.url, &[]);
        let mut extracted_files = Vec::new();
        let mut first_problem = None;
        let mut cancelled = false;
        let mut seen = HashSet::new();
        for set in unpack::sets_among(&present) {
            if cancel.is_cancelled() {
                cancelled = true;
                break;
            }
            if !seen.insert(set.name()) {
                continue;
            }
            if !matches!(set.completeness(), Completeness::Complete) {
                continue;
            }
            let Some(_claim) = unpack::claim(&set) else {
                continue;
            };
            let unpacked = unpack::unpack(
                &Request {
                    set: &set,
                    passwords: &tried.passwords,
                    place,
                    target_folder,
                    work_folder,
                    disks: self.disks.as_ref(),
                    cancel,
                },
                &mut |_, _| {},
            );
            match unpacked {
                Ok(unpacked) => {
                    if let Some(number) = unpacked.password
                        && number > tried.listed
                        && let Some(password) =
                            tried.passwords.get(number - 1).and_then(Password::new)
                    {
                        self.passwords.remember(&video.url, &password);
                    }
                    debug_log::write(
                        Area::Torrents,
                        format_args!(
                            "{}: unpacked {} files to {}, the archive kept",
                            set.name(),
                            unpacked.files.len(),
                            unpacked.placed.display()
                        ),
                    );
                    extracted_files.extend(unpacked.files);
                }
                Err(UnpackError::Cancelled) => {
                    cancelled = true;
                    break;
                }
                Err(UnpackError::Problem(problem)) => {
                    debug_log::write(
                        Area::Torrents,
                        format_args!("{}: couldn't unpack it: {problem}", set.name()),
                    );
                    first_problem.get_or_insert(DownloadError::Unpack {
                        archive: set.name(),
                        problem,
                    });
                }
            }
        }
        (extracted_files, first_problem, cancelled)
    }
}

/// Top-level names placed under `target` by unpacking, preserving order without duplicates.
fn top_names_under(target: &Path, files: &[PathBuf]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut top = Vec::new();
    for path in files {
        let Ok(relative) = path.strip_prefix(target) else {
            continue;
        };
        let Some(first) = relative.components().next() else {
            continue;
        };
        let name = first.as_os_str().to_string_lossy().into_owned();
        if !name.is_empty() && seen.insert(name.to_lowercase()) {
            top.push(name);
        }
    }
    top
}

/// Whether a torrent's files are complete in its folder: it seeds, or it's Finished.
fn is_finished(state: TorrentState) -> bool {
    matches!(state, TorrentState::Finished | TorrentState::Seeding)
}

/// A file's place in a torrent's folder: its path in the torrent, "/" between its parts.
fn inside(folder: &Path, path: &str) -> PathBuf {
    path.split('/')
        .filter(|part| !part.is_empty())
        .fold(folder.to_path_buf(), |whole, part| whole.join(part))
}
