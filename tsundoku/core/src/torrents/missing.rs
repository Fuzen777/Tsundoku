//! Missing files: a torrent's files moved or deleted behind Tsundoku's back. A thread looks at the files of the
//! torrents that have some in their folder and that the engine doesn't write (finished, seeding, paused or waiting in
//! line) at the start and every minute, asking the disk only for their sizes: a folder of a few files file by file, one
//! of more listed once. A torrent whose files can't be told about (its drive unplugged, a share offline) is passed by
//! until they can.
//!
//! Files gone are mostly the user's own doing, so a torrent whose files were complete has served its purpose: it leaves
//! Torrents quietly (out of the engine if it was seeding), and its History entry stays, as a cleared finished download's
//! does; History's Locate Files… finds them if they only moved. One whose seeding archives were removed after
//! unpacking is judged by what it unpacked instead, as History has it, since its archives are gone on purpose. One
//! still downloading needs attention, since what it downloaded is lost unless it's found: it's no longer looked at
//! until Locate Files… finds its files elsewhere (or where they were, put back), or Try Again or Restart downloads them
//! again, so a long list isn't looked at over and over for files known to be gone.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::moving::drive_root;
use super::{Entry, TorrentError, TorrentState, Torrents, find, shown_name};
use crate::debug_log::{self, Area};
use crate::downloads::DownloadError;
use crate::sync::lock;

/// How often the thread looks at the torrents' files.
pub const LOOK_EVERY: Duration = Duration::from_secs(60);

/// How many of a folder's files are asked about one by one. A folder holding more is listed once instead, which gives
/// every file's size in one answer, and one request rather than one a file on a network drive.
const ASKED_ONE_BY_ONE: usize = 4;

/// What the disk says of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OnDisk {
    /// There, of this size.
    Size(u64),
    /// Not there, on a drive that is.
    Absent,
    /// Can't tell: its drive isn't there (unplugged, a share offline), or the disk wouldn't say.
    Unknown,
}

/// What the disk says of each of these files, in their order: their paths in a torrent ("/" between their parts),
/// inside `folder`.
pub(super) fn look_at(folder: &Path, paths: &[&str]) -> Vec<OnDisk> {
    let root = drive_root(folder);
    if !root.as_os_str().is_empty() && !root.exists() {
        return vec![OnDisk::Unknown; paths.len()];
    }
    let mut found = vec![OnDisk::Unknown; paths.len()];
    // Each folder by its path in lowercase: the folder, and its files by their names in lowercase, with their places.
    let mut by_folder: HashMap<String, (PathBuf, Vec<(String, usize)>)> = HashMap::new();
    for (place, path) in paths.iter().enumerate() {
        let file = inside(folder, path);
        let (Some(parent), Some(name)) = (file.parent(), file.file_name()) else {
            continue;
        };
        by_folder
            .entry(parent.to_string_lossy().to_lowercase())
            .or_insert_with(|| (parent.to_path_buf(), Vec::new()))
            .1
            .push((name.to_string_lossy().to_lowercase(), place));
    }
    for (parent, files) in by_folder.into_values() {
        if files.len() > ASKED_ONE_BY_ONE {
            match fs::read_dir(&parent) {
                Ok(entries) => {
                    let mut sizes: HashMap<String, OnDisk> = HashMap::new();
                    for entry in entries.flatten() {
                        let on_disk = match entry.metadata() {
                            Ok(metadata) if metadata.is_file() => OnDisk::Size(metadata.len()),
                            Ok(_) => OnDisk::Absent,
                            Err(_) => OnDisk::Unknown,
                        };
                        sizes.insert(entry.file_name().to_string_lossy().to_lowercase(), on_disk);
                    }
                    for (name, place) in files {
                        found[place] = sizes.get(&name).copied().unwrap_or(OnDisk::Absent);
                    }
                    continue;
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    for (_, place) in files {
                        found[place] = OnDisk::Absent;
                    }
                    continue;
                }
                // Asked about one by one, below.
                Err(_) => {}
            }
        }
        for (_, place) in files {
            found[place] = match fs::metadata(inside(folder, paths[place])) {
                Ok(metadata) if metadata.is_file() => OnDisk::Size(metadata.len()),
                // A folder where the file should be.
                Ok(_) => OnDisk::Absent,
                Err(error) if error.kind() == io::ErrorKind::NotFound => OnDisk::Absent,
                Err(_) => OnDisk::Unknown,
            };
        }
    }
    found
}

/// A file's place in a folder: its path in the torrent, "/" between its parts.
fn inside(folder: &Path, path: &str) -> PathBuf {
    path.split('/')
        .filter(|part| !part.is_empty())
        .fold(folder.to_path_buf(), |whole, part| whole.join(part))
}

/// The files a torrent's download takes: their places in its list, their paths and their sizes.
fn picked_files(entry: &Entry) -> Vec<(usize, String, u64)> {
    entry
        .files
        .iter()
        .flatten()
        .enumerate()
        .filter(|(_, file)| file.picked)
        .map(|(place, file)| (place, file.path.clone(), file.size))
        .collect()
}

/// Which files are missing, said in a line: the first one's path, and how many others. A file of another size than
/// the torrent's says so.
fn described(missing: &[(&str, bool)]) -> String {
    let Some((first, resized)) = missing.first() else {
        return String::new();
    };
    let first = if *resized {
        format!("{first} (another size)")
    } else {
        (*first).to_owned()
    };
    match missing.len() {
        1 => first,
        2 => format!("{first} and 1 other file"),
        count => format!("{first} and {} other files", count - 1),
    }
}

/// A torrent the look takes, as it was when the look began.
struct Looked {
    id: i64,
    state: TorrentState,
    folder: String,
    done: u64,
    files: Vec<(usize, String, u64)>,
    /// Its files picked seen in its folder before, by their places, while it downloads.
    seen: HashSet<usize>,
    /// For one whose seeding archives were removed after unpacking: its History entry, whose files (what it unpacked)
    /// are looked at instead, since its own are gone on purpose.
    unpacked: Option<i64>,
}

/// What a look found of a torrent.
enum Verdict {
    /// Every file that should be there is.
    Fine,
    /// Its drive or its disk wouldn't say.
    CantTell,
    /// These files are missing: their paths, and whether each is there but of another size.
    Missing(Vec<(String, bool)>),
}

/// What the disk says of each of these files, by their full paths.
fn look_at_paths(paths: &[String]) -> Vec<OnDisk> {
    paths
        .iter()
        .map(|path| {
            let path = Path::new(path);
            let root = drive_root(path);
            if !root.as_os_str().is_empty() && !root.exists() {
                return OnDisk::Unknown;
            }
            match fs::metadata(path) {
                Ok(metadata) if metadata.is_file() => OnDisk::Size(metadata.len()),
                Ok(_) => OnDisk::Absent,
                Err(error) if error.kind() == io::ErrorKind::NotFound => OnDisk::Absent,
                Err(_) => OnDisk::Unknown,
            }
        })
        .collect()
}

/// Whether what a torrent unpacked is all still there, for one whose seeding archives were removed after unpacking:
/// each of `paths` (full paths) at all, whatever its size, since an unpacked file is the user's to change. Which are
/// missing are named by their file names.
fn judge_unpacked(paths: &[String]) -> Verdict {
    if paths.is_empty() {
        return Verdict::CantTell;
    }
    let found = look_at_paths(paths);
    let missing: Vec<(String, bool)> = paths
        .iter()
        .zip(&found)
        .filter(|(_, on_disk)| **on_disk == OnDisk::Absent)
        .map(|(path, _)| {
            let name = Path::new(path)
                .file_name()
                .map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned());
            (name, false)
        })
        .collect();
    if !missing.is_empty() {
        return Verdict::Missing(missing);
    }
    if found.contains(&OnDisk::Unknown) {
        return Verdict::CantTell;
    }
    Verdict::Fine
}

/// Whether a torrent's files are as they should be: for one whose files were complete, each file picked is there at
/// its size; for one still downloading, each file picked seen there before still is, and something is there at all
/// once it downloaded some. `seen` gets the files there now.
fn judge(looked: &Looked, found: &[OnDisk], seen: &mut HashSet<usize>) -> Verdict {
    let complete = matches!(looked.state, TorrentState::Finished | TorrentState::Seeding);
    let mut missing = Vec::new();
    let mut unknown = false;
    for ((place, path, size), on_disk) in looked.files.iter().zip(found) {
        match on_disk {
            OnDisk::Size(length) => {
                seen.insert(*place);
                if complete && length != size {
                    missing.push((path.clone(), true));
                }
            }
            OnDisk::Absent if complete || looked.seen.contains(place) => {
                missing.push((path.clone(), false));
            }
            OnDisk::Absent => {}
            OnDisk::Unknown => unknown = true,
        }
    }
    // Downloading, with some of it downloaded, and nothing of it there: the whole of it went. Those seen before say
    // which went; without any (a first look since the app started), every file it takes is said.
    let nothing_there = found.iter().all(|on_disk| *on_disk == OnDisk::Absent);
    if !complete
        && looked.done > 0
        && nothing_there
        && missing.is_empty()
        && !looked.files.is_empty()
    {
        return Verdict::Missing(
            looked
                .files
                .iter()
                .map(|(_, path, _)| (path.clone(), false))
                .collect(),
        );
    }
    if !missing.is_empty() {
        return Verdict::Missing(missing);
    }
    if unknown {
        return Verdict::CantTell;
    }
    Verdict::Fine
}

impl Torrents {
    /// Looks at the files of every torrent that has some in its folder and that the engine doesn't write: finished,
    /// seeding, paused, or waiting in line. One whose files were complete and are no longer all there (or of another
    /// size) leaves Torrents for History, out of the engine if it was seeding; one downloading whose files went needs
    /// attention, and is left out of later looks. A thread calls it every `LOOK_EVERY`; tests call it themselves.
    pub fn look_for_missing_files(&self) {
        self.look_among(None);
    }

    /// Looks at one torrent's files now, as the minute's look would: Open File or Show in Folder found one of them
    /// gone, so it needn't wait for the next look to leave Torrents for History (or need attention). Whether it did.
    pub fn look_at_files_now(&self, id: i64) -> bool {
        self.look_among(Some(id))
    }

    /// The look, at every torrent it takes or only at `only`; whether `only` left Torrents or needs attention.
    fn look_among(&self, only: Option<i64>) -> bool {
        let mut became_missing = false;
        let looked: Vec<Looked> = {
            let mut state = lock(&self.state);
            if state.closed {
                return false;
            }
            let watched: Vec<i64> = state
                .entries
                .iter()
                .filter(|entry| {
                    only.is_none_or(|id| entry.id == id)
                        && matches!(
                        entry.state,
                        TorrentState::Finished
                            | TorrentState::Seeding
                            | TorrentState::Stopped
                            | TorrentState::Waiting
                    ) && entry.download_folder.is_some()
                        // One whose seeding archives were removed: by what it unpacked, as History has it.
                        && (!entry.archives_cleaned
                            || (entry.state == TorrentState::Finished && entry.history_id.is_some()))
                        && !entry.cleanup_pending
                        && !state.restarting.contains(&entry.id)
                        && !state.moving.contains_key(&entry.id)
                        && !state.finishing.contains_key(&entry.id)
                        && !state.cleaning.contains_key(&entry.id)
                })
                .map(|entry| entry.id)
                .collect();
            // What was seen of the others is forgotten: they run, or they're done with.
            if only.is_none() {
                state.present_files.retain(|id, _| watched.contains(id));
            }
            state
                .entries
                .iter()
                .filter(|entry| watched.contains(&entry.id))
                .map(|entry| Looked {
                    id: entry.id,
                    state: entry.state,
                    folder: entry.download_folder.clone().unwrap_or_default(),
                    done: entry.done,
                    files: picked_files(entry),
                    seen: state
                        .present_files
                        .get(&entry.id)
                        .cloned()
                        .unwrap_or_default(),
                    unpacked: entry.history_id.filter(|_| entry.archives_cleaned),
                })
                .collect()
        };
        let mut changed = false;
        let mut gone = Vec::new();
        for torrent in looked {
            let paths: Vec<&str> = torrent
                .files
                .iter()
                .map(|(_, path, _)| path.as_str())
                .collect();
            let mut seen = HashSet::new();
            let verdict = if let Some(history_id) = torrent.unpacked {
                match self.history.files_of(history_id) {
                    Ok(files) => {
                        judge_unpacked(&files.into_iter().map(|file| file.path).collect::<Vec<_>>())
                    }
                    Err(_) => Verdict::CantTell,
                }
            } else {
                let found = look_at(Path::new(&torrent.folder), &paths);
                judge(&torrent, &found, &mut seen)
            };
            let mut state = lock(&self.state);
            if state.closed {
                return false;
            }
            // Unless it changed meanwhile (started, restarted, moved, removed).
            let unchanged = !state.restarting.contains(&torrent.id)
                && !state.moving.contains_key(&torrent.id)
                && !state.cleaning.contains_key(&torrent.id)
                && state.entries.iter().any(|entry| {
                    entry.id == torrent.id
                        && entry.archives_cleaned == torrent.unpacked.is_some()
                        && !entry.cleanup_pending
                        && entry.state == torrent.state
                        && entry.done == torrent.done
                        && entry.download_folder.as_deref() == Some(torrent.folder.as_str())
                });
            if !unchanged {
                continue;
            }
            let missing = match verdict {
                Verdict::Fine => {
                    state.present_files.insert(torrent.id, seen);
                    continue;
                }
                Verdict::CantTell => continue,
                Verdict::Missing(missing) => missing,
            };
            let listed: Vec<(&str, bool)> = missing
                .iter()
                .map(|(path, resized)| (path.as_str(), *resized))
                .collect();
            let detail = described(&listed);
            state.present_files.remove(&torrent.id);
            let id = torrent.id;
            let Ok(entry) = find(&mut state.entries, id) else {
                continue;
            };
            debug_log::write(
                Area::Torrents,
                format_args!(
                    "#{id} {}: {} of its files are missing from {} ({detail})",
                    shown_name(entry),
                    missing.len(),
                    torrent
                        .unpacked
                        .map_or(torrent.folder.as_str(), |_| "where it unpacked"),
                ),
            );
            became_missing |= only == Some(id);
            if matches!(entry.state, TorrentState::Finished | TorrentState::Seeding) {
                // Done with: History keeps it.
                gone.push(id);
                continue;
            }
            entry.problem = Some(TorrentError::FilesGone {
                folder: torrent.folder.clone(),
                detail,
            });
            entry.state = TorrentState::NeedsAttention;
            entry.queued_at = None;
            let _ = self.store.update(entry);
            state.holds.remove(&id);
            changed = true;
        }
        self.leave_for_history(&gone);
        if changed {
            self.schedule();
            self.notify();
        }
        became_missing
    }

    /// Locate Files…, for a torrent needing attention because some of what it downloaded is gone: `folder` is where
    /// its files are now, the folder holding them as its folder did, or for a torrent of several files the folder of
    /// its name itself. Once they're found there (one at least, none larger than it should be), it takes that folder and
    /// is paused, so Resume goes on from what's there. Its history entry follows. `NotLocated` otherwise, leaving it as
    /// it was. (A finished torrent whose files go leaves for History, where its own Locate Files… finds them.)
    pub fn locate(&self, id: i64, folder: &str) -> Result<(), DownloadError> {
        let (files, old_folder) = {
            let state = lock(&self.state);
            let entry = state
                .entries
                .iter()
                .find(|entry| entry.id == id)
                .ok_or(DownloadError::NotFound)?;
            if !matches!(
                (&entry.state, &entry.problem),
                (
                    TorrentState::NeedsAttention,
                    Some(TorrentError::FilesGone { .. })
                )
            ) {
                return Err(DownloadError::WrongState);
            }
            (
                picked_files(entry),
                entry.download_folder.clone().unwrap_or_default(),
            )
        };
        let picked = PathBuf::from(folder.trim());
        // The folder holding its files, or the folder of its name for a torrent of several.
        let mut candidates = vec![picked.clone()];
        if let (Some(name), Some(parent)) = (picked.file_name(), picked.parent())
            && files.iter().all(|(_, path, _)| {
                path.split('/').filter(|part| !part.is_empty()).count() > 1
                    && path
                        .split('/')
                        .next()
                        .is_some_and(|top| top.eq_ignore_ascii_case(&name.to_string_lossy()))
            })
        {
            candidates.push(parent.to_path_buf());
        }
        let paths: Vec<&str> = files.iter().map(|(_, path, _)| path.as_str()).collect();
        let scan_started = debug_log::verbose().then(Instant::now);
        let mut located = None;
        for candidate in &candidates {
            let found = look_at(candidate, &paths);
            let any = found
                .iter()
                .any(|on_disk| matches!(on_disk, OnDisk::Size(_)));
            let too_large = files.iter().zip(&found).any(
                |((_, _, size), on_disk)| matches!(on_disk, OnDisk::Size(length) if length > size),
            );
            let fits = any && !too_large;
            if fits {
                located = Some(candidate.clone());
                break;
            }
        }
        if let Some(scan_started) = scan_started {
            debug_log::write_verbose(
                Area::Torrents,
                format_args!(
                    "#{id} missing-file scan checked {} folder candidate(s) in {}",
                    candidates.len(),
                    debug_log::format_elapsed(scan_started.elapsed())
                ),
            );
        }
        let Some(located) = located else {
            debug_log::write(
                Area::Torrents,
                format_args!("#{id}: its files weren't found in {}", picked.display()),
            );
            return Err(DownloadError::Torrent {
                error: TorrentError::NotLocated {
                    folder: picked.display().to_string(),
                    detail: "none of its files".to_owned(),
                },
            });
        };
        let history_id;
        {
            let mut state = lock(&self.state);
            let index = state
                .entries
                .iter()
                .position(|entry| entry.id == id)
                .ok_or(DownloadError::NotFound)?;
            let entry = &mut state.entries[index];
            if entry.state != TorrentState::NeedsAttention {
                return Err(DownloadError::WrongState);
            }
            entry.download_folder = Some(located.display().to_string());
            entry.problem = None;
            entry.state = TorrentState::Stopped;
            entry.queued_at = None;
            history_id = entry.history_id;
            debug_log::write(
                Area::Torrents,
                format_args!(
                    "#{id} {}: its files found in {}",
                    shown_name(entry),
                    located.display()
                ),
            );
            self.store.update(entry)?;
            state.present_files.remove(&id);
            state.files_changed.remove(&id);
            // What was kept of it may not fit the files found: they're checked when it next runs.
            if let Some(hash) = state.entries[index].hash() {
                self.store.forget_resume_data(hash);
            }
        }
        let part = self.moved_part_of(id);
        self.history_follows(
            id,
            history_id,
            part.as_deref(),
            Path::new(&old_folder),
            &located,
        );
        self.notify();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn looked(state: TorrentState, done: u64, seen: &[usize]) -> Looked {
        Looked {
            id: 1,
            state,
            folder: String::new(),
            done,
            files: vec![
                (0, "Holiday/notes.txt".to_owned(), 5),
                (2, "Holiday/photos/beach.jpg".to_owned(), 7),
            ],
            seen: seen.iter().copied().collect(),
            unpacked: None,
        }
    }

    #[test]
    fn complete_files_must_all_be_there_at_their_size() {
        let mut seen = HashSet::new();
        let finished = looked(TorrentState::Finished, 12, &[]);
        assert!(matches!(
            judge(&finished, &[OnDisk::Size(5), OnDisk::Size(7)], &mut seen),
            Verdict::Fine
        ));
        let Verdict::Missing(missing) =
            judge(&finished, &[OnDisk::Size(4), OnDisk::Absent], &mut seen)
        else {
            panic!("missing");
        };
        assert_eq!(
            missing,
            [
                ("Holiday/notes.txt".to_owned(), true),
                ("Holiday/photos/beach.jpg".to_owned(), false)
            ]
        );
        assert!(
            matches!(
                judge(&finished, &[OnDisk::Size(5), OnDisk::Unknown], &mut seen),
                Verdict::CantTell
            ),
            "a drive that won't say isn't taken as files gone"
        );
    }

    #[test]
    fn a_download_misses_only_files_seen_before_or_everything() {
        let mut seen = HashSet::new();
        let first = looked(TorrentState::Stopped, 3, &[]);
        assert!(matches!(
            judge(&first, &[OnDisk::Size(5), OnDisk::Absent], &mut seen),
            Verdict::Fine
        ));
        assert_eq!(
            seen,
            HashSet::from([0]),
            "a file not downloaded yet isn't there"
        );
        let later = looked(TorrentState::Stopped, 3, &[0]);
        let Verdict::Missing(missing) = judge(
            &later,
            &[OnDisk::Absent, OnDisk::Absent],
            &mut HashSet::new(),
        ) else {
            panic!("missing");
        };
        assert_eq!(
            missing,
            [("Holiday/notes.txt".to_owned(), false)],
            "the file seen before went; the other was never there"
        );
        let unseen = looked(TorrentState::Stopped, 3, &[]);
        let Verdict::Missing(missing) = judge(
            &unseen,
            &[OnDisk::Absent, OnDisk::Absent],
            &mut HashSet::new(),
        ) else {
            panic!("missing");
        };
        assert_eq!(
            missing.len(),
            2,
            "nothing of it is there although it had some, and none was seen before"
        );
        let Verdict::Missing(missing) = judge(
            &later,
            &[OnDisk::Absent, OnDisk::Size(7)],
            &mut HashSet::new(),
        ) else {
            panic!("missing");
        };
        assert_eq!(missing, [("Holiday/notes.txt".to_owned(), false)]);
        let nothing_yet = looked(TorrentState::Waiting, 0, &[]);
        assert!(matches!(
            judge(
                &nothing_yet,
                &[OnDisk::Absent, OnDisk::Absent],
                &mut HashSet::new()
            ),
            Verdict::Fine
        ));
    }

    #[test]
    fn missing_files_are_said_by_the_first_and_how_many_others() {
        assert_eq!(described(&[("a.txt", false)]), "a.txt");
        assert_eq!(
            described(&[("a.txt", true), ("b.txt", false)]),
            "a.txt (another size) and 1 other file"
        );
        assert_eq!(
            described(&[("a.txt", false), ("b.txt", false), ("c.txt", false)]),
            "a.txt and 2 other files"
        );
    }

    #[test]
    fn a_folder_of_many_files_is_listed_once_and_one_of_few_asked_file_by_file() {
        let folder = tempfile::tempdir().unwrap();
        let many = folder.path().join("Many");
        fs::create_dir_all(&many).unwrap();
        for number in 0..6 {
            fs::write(many.join(format!("{number}.bin")), vec![0_u8; number]).unwrap();
        }
        fs::create_dir_all(folder.path().join("Few")).unwrap();
        fs::write(folder.path().join("Few").join("one.txt"), b"one").unwrap();
        let paths = [
            "Many/0.bin",
            "Many/3.BIN",
            "Many/5.bin",
            "Many/4.bin",
            "Many/1.bin",
            "Many/gone.bin",
            "Few/one.txt",
            "Few/two.txt",
            "Nowhere/three.txt",
        ];
        assert_eq!(
            look_at(folder.path(), &paths),
            [
                OnDisk::Size(0),
                OnDisk::Size(3),
                OnDisk::Size(5),
                OnDisk::Size(4),
                OnDisk::Size(1),
                OnDisk::Absent,
                OnDisk::Size(3),
                OnDisk::Absent,
                OnDisk::Absent,
            ]
        );
    }
}
