//! Deleting what a torrent downloaded, for Remove with its files and Restart: only the files picked, the engine's file of
//! parts beside them, and the folders left empty. The core does it rather than the engine, whose own deletion takes every
//! file the torrent names, a file left out that was there before the torrent included (episodes 1 to 10 of a season whose
//! last two alone are picked).

use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::Instant;

use super::moving::{
    IN_USE_WAIT, Retried, inside, part_file_names, remove_empty_folders, retrying,
};
use super::{Entry, TorrentEngine, TorrentError, TorrentState};
use crate::cancel::CancelToken;

/// The files a torrent removed or restarted leaves to be deleted, once the list's lock is let go.
pub(super) struct Deletion {
    id: i64,
    /// The engine has it: it lets go of its files first.
    in_engine: bool,
    /// Where they are: its folder (the one apart while it's unfinished), then the one they move into once some may be there.
    folders: Vec<PathBuf>,
    /// The files picked, by their paths in the torrent, "/" between their parts.
    files: Vec<String>,
    /// The engine's files of parts, at the top of each folder.
    part_files: Vec<String>,
}

impl Deletion {
    /// What `entry` downloaded; `None` when there's nothing to delete nor to take out of the engine: one never started, or
    /// whose archives were cleaned up once seeded.
    pub(super) fn of(entry: &Entry, in_engine: bool) -> Option<Self> {
        let folder = entry
            .download_folder
            .as_ref()
            .filter(|_| in_engine || !entry.archives_cleaned);
        if folder.is_none() && !in_engine {
            return None;
        }
        // Moving, or stopped partway through a move: some are in its own folder already. Before it moves, nothing there is
        // its own, whatever the names. The folder they leave comes first, so a file on its way is found where it went.
        let moved_some = entry.state == TorrentState::Moving
            || matches!(entry.problem, Some(TorrentError::MoveFailed { .. }));
        let moved_to = entry.move_to.as_ref().filter(|_| moved_some);
        Some(Self {
            id: entry.id,
            in_engine,
            folders: folder
                .into_iter()
                .chain(moved_to)
                .map(PathBuf::from)
                .collect(),
            files: entry
                .files
                .iter()
                .flatten()
                .filter(|file| file.picked)
                .map(|file| file.path.clone())
                .collect(),
            part_files: part_file_names(entry),
        })
    }

    /// Deletes them, once the engine let go of them. Goes on past a file that can't be, and answers why the first couldn't.
    pub(super) fn run(&self, engine: &dyn TorrentEngine) -> Result<(), TorrentError> {
        let mut first_error = None;
        if self.in_engine
            && let Err(error) = engine.release(self.id)
        {
            first_error = Some(error);
        }
        // Cancelled once a file stayed in use for as long as one is waited for, so the others are only tried once.
        let waited = CancelToken::default();
        for folder in &self.folders {
            for path in self.files.iter().chain(&self.part_files) {
                let file = inside(folder, path);
                let started = Instant::now();
                let mut last_error = None;
                let deleted = retrying(&waited, || match fs::remove_file(&file) {
                    Err(error) if error.kind() != io::ErrorKind::NotFound => {
                        last_error = Some(error.to_string());
                        Err(error)
                    }
                    _ => Ok(()),
                });
                match deleted {
                    Ok(()) => remove_empty_folders(&file, folder),
                    Err(Retried::Cancelled | Retried::Failed(_)) => {
                        if started.elapsed() >= IN_USE_WAIT {
                            waited.cancel();
                        }
                        first_error.get_or_insert(TorrentError::FilesNotDeleted {
                            detail: format!(
                                "{}: {}",
                                file.display(),
                                last_error.unwrap_or_default()
                            ),
                        });
                    }
                }
            }
        }
        first_error.map_or(Ok(()), Err)
    }
}
