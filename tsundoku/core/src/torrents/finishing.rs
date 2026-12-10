//! Finishing a torrent, once every file picked is downloaded, whether it seeds or not: its history entry, as a shared
//! folder's (its files picked
//! with their full paths, and their paths in the torrent, which Downloaded Before and the ticks of a torrent added again
//! go by), then its archives unpacked beside them as Settings → Archives or a rule says, and kept whatever Settings
//! says, since seeding needs every file where the engine wrote it. It runs on a thread of its own; one that finished
//! while the app closed without its entry gets it at the next start.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::thread;

use super::{TorrentState, Torrents, find, seconds_since_epoch, shown_name, video_of};
use crate::cancel::CancelToken;
use crate::debug_log::{self, Area};
use crate::downloads::DownloadError;
use crate::history::{NewDownload, SavedFile};
use crate::metadata::VideoInfo;
use crate::passwords::Password;
use crate::rules::{self, RuleSubject};
use crate::settings::UnpackPlace;
use crate::sync::lock;
use crate::unpack::{self, Completeness, Request, UnpackError};

/// Where a torrent's archives are unpacked first, in its folder, before what they hold goes beside them.
const WORK_FOLDER: &str = ".tsundoku-unpacking";

impl Torrents {
    /// Finishes a torrent on a thread of its own: its history entry, then its archives.
    pub(super) fn spawn_finishing(&self, id: i64) {
        let cancel = CancelToken::new();
        {
            let mut state = lock(&self.state);
            if state.closed || state.finishing.contains_key(&id) {
                return;
            }
            state.finishing.insert(id, cancel.clone());
        }
        let me = self.me.clone();
        let spawned = thread::Builder::new()
            .name("torrent-finishing".to_owned())
            .spawn(move || {
                if let Some(torrents) = me.upgrade() {
                    torrents.finish(id, &cancel);
                    lock(&torrents.state).finishing.remove(&id);
                    torrents.notify();
                }
            });
        if spawned.is_err() {
            lock(&self.state).finishing.remove(&id);
        }
    }

    /// Records a finished torrent in the history, unless it is already, then unpacks its archives when Settings →
    /// Archives or a rule says to, keeping them.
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
        let download = NewDownload {
            preset: String::new(),
            file_path: first.1.display().to_string(),
            files: picked
                .iter()
                .map(|(_, path, size)| SavedFile {
                    path: path.display().to_string(),
                    size: i64::try_from(*size).ok(),
                })
                .collect(),
            file_size: i64::try_from(picked.iter().map(|(_, _, size)| size).sum::<u64>()).ok(),
            format: None,
            downloaded_at: entry.finished_at.unwrap_or_else(seconds_since_epoch),
            kind: RuleSubject {
                video: &video,
                preset: None,
            }
            .kind(),
            share_paths: picked.iter().map(|(path, _, _)| path.clone()).collect(),
        };
        match self.history.record(&video, &download) {
            Ok(history_id) => {
                let mut state = lock(&self.state);
                // Unless Restart sent it back in line meanwhile: its next entry comes once it's complete again.
                if let Ok(kept) = find(&mut state.entries, id)
                    && is_finished(kept.state)
                {
                    kept.history_id = Some(history_id);
                    let _ = self.store.update(kept);
                }
                debug_log::write(
                    Area::Torrents,
                    format_args!(
                        "#{id} {} in the history, download #{history_id}",
                        shown_name(&entry)
                    ),
                );
            }
            Err(error) => {
                debug_log::write(
                    Area::Torrents,
                    format_args!(
                        "#{id} {} couldn't go in the history: {error}",
                        shown_name(&entry)
                    ),
                );
                return;
            }
        }
        self.notify();

        let Some(place) = self.unpack_place(&entry.rule_id, &video) else {
            return;
        };
        let files: Vec<PathBuf> = picked.into_iter().map(|(_, path, _)| path).collect();
        lock(&self.state).unpacking.insert(id);
        self.notify();
        let problem = self.unpack_archives(&video, &files, &folder, place, cancel);
        {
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
        }
        self.notify();
    }

    /// Where a torrent's archives are unpacked, as for a download: the rule's choice (the rule picked for it first),
    /// else Settings → Archives' when it's on; `None` when they aren't.
    fn unpack_place(&self, rule_id: &Option<String>, video: &VideoInfo) -> Option<UnpackPlace> {
        let settings = self.settings.get();
        let decided = rules::unpacking_rule(
            &settings.rules.list,
            &RuleSubject {
                video,
                preset: None,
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

    /// Unpacks the archives among a finished torrent's files beside them, keeping them, with the passwords Tsundoku
    /// knows; one whose parts aren't all there, or of a kind Tsundoku doesn't read, is left as it is. The first problem,
    /// if one couldn't be unpacked.
    fn unpack_archives(
        &self,
        video: &VideoInfo,
        files: &[PathBuf],
        folder: &Path,
        place: UnpackPlace,
        cancel: &CancelToken,
    ) -> Option<DownloadError> {
        let present: Vec<PathBuf> = files.iter().filter(|file| file.exists()).cloned().collect();
        let tried = self.passwords.for_archive(&video.url, &[]);
        let work_folder = folder.join(WORK_FOLDER);
        let mut first_problem = None;
        let mut seen = HashSet::new();
        for set in unpack::sets_among(&present) {
            if cancel.is_cancelled() || !seen.insert(set.name()) {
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
                    work_folder: &work_folder,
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
                }
                Err(UnpackError::Cancelled) => break,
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
        first_problem
    }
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
