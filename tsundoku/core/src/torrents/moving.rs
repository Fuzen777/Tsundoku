//! Unfinished torrents downloaded apart (Settings → Torrents → Unfinished Torrents): a torrent downloads into a folder
//! of its own until its files are complete, then they move into the folder the rules (or the folder picked) gave it at
//! Start, so an app watching that folder (Hydrus's import folder, a media server) never takes half a file. By default
//! the folder apart is on the same drive as the torrent's folder, so the move is a rename, instant whatever the size,
//! and nothing half-written ever shows there; with a folder picked on another drive, each file is copied under a
//! temporary name no other app can open, then renamed.
//!
//! The core moves the files itself, the torrent out of the engine meanwhile: a close mid-move stops between two files
//! (a copy under way is deleted), and the next start goes on, each file found either where it was or where it went.
//! Once moved, the torrent is recorded in the history and seeds from its folder, from the resume data kept when it
//! completed, so nothing is checked again; or it's Finished, when Settings → Torrents or a rule says not to seed (a
//! folder another app takes files from).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use super::{Contents, Entry, TorrentError, TorrentState, Torrents, find, shown_name, video_of};
use crate::cancel::CancelToken;
use crate::debug_log::{self, Area};
use crate::downloads::DownloadError;
use crate::room;
use crate::rules::{self, RuleSubject};
use crate::settings::{SeedUntil, SeedingSettings, TorrentUnfinishedSettings};
use crate::sync::lock;

/// The name of the folder unfinished torrents download into, by default.
pub const UNFINISHED_FOLDER: &str = "Unfinished Torrents";

/// How long a file the engine just let go of may stay in use (its handles close a moment after it leaves the engine, and
/// an antivirus may look at it), during which a move is tried again.
pub(super) const IN_USE_WAIT: Duration = Duration::from_secs(20);

/// How long between two tries at a file in use.
const IN_USE_RETRY: Duration = Duration::from_millis(250);

/// How much a copy reads and writes at a time, between two looks at whether it's cancelled.
const COPY_CHUNK: usize = 8 * 1024 * 1024;

/// The end of a file's temporary name while it's copied to another drive.
pub(super) const COPYING_SUFFIX: &str = ".tsundoku-moving";

/// Where a torrent bound for `destination` downloads until its files are complete, or `None` to download straight into
/// it: the folder picked in Settings, else Unfinished Torrents on the destination's drive (`default_unfinished_folder`).
/// Never the destination itself, nor a folder holding it.
pub fn unfinished_folder(
    settings: &TorrentUnfinishedSettings,
    root: &Path,
    destination: &Path,
) -> Option<PathBuf> {
    if !settings.on {
        return None;
    }
    let folder = match settings.folder.as_deref() {
        Some(folder) => PathBuf::from(folder),
        None => default_unfinished_folder(root, destination),
    };
    usable(&folder, destination).then_some(folder)
}

/// The folder apart on the destination's drive: Unfinished Torrents in the torrents' root folder (Settings → Torrents →
/// Torrent Folder, else the download folder) when it's on that drive, else at the top of the drive. The move is then a
/// rename.
pub fn default_unfinished_folder(root: &Path, destination: &Path) -> PathBuf {
    if same_drive(root, destination) {
        root.join(UNFINISHED_FOLDER)
    } else {
        drive_root(destination).join(UNFINISHED_FOLDER)
    }
}

/// Whether a folder can hold a torrent bound for `destination` until it's complete: not the destination, nor a folder
/// the destination is in, which moving out of would leave half-moved.
pub(super) fn usable(unfinished: &Path, destination: &Path) -> bool {
    !within(destination, unfinished)
}

/// Whether two folders are on the same drive ("C:\", "\\server\share\"), so a file moves between them by a rename.
pub fn same_drive(one: &Path, other: &Path) -> bool {
    path_key(&drive_root(one)) == path_key(&drive_root(other))
}

/// The top of a folder's drive: "G:\", "\\server\share\", or "/" elsewhere.
pub(super) fn drive_root(folder: &Path) -> PathBuf {
    folder
        .components()
        .take_while(|part| matches!(part, Component::Prefix(_) | Component::RootDir))
        .collect()
}

/// Whether `inner` is `outer` or inside it, letter case aside, as Windows compares paths.
pub(super) fn within(inner: &Path, outer: &Path) -> bool {
    let (inner, outer) = (path_key(inner), path_key(outer));
    inner.len() >= outer.len() && inner[..outer.len()] == outer[..]
}

/// A path's parts in lowercase, without "." parts, to compare paths as Windows does.
pub(super) fn path_key(path: &Path) -> Vec<String> {
    path.components()
        .filter(|part| !matches!(part, Component::CurDir))
        .map(|part| part.as_os_str().to_string_lossy().to_lowercase())
        .collect()
}

/// A file's place in a folder: its path in the torrent, "/" between its parts.
pub(super) fn inside(folder: &Path, path: &str) -> PathBuf {
    path.split('/')
        .filter(|part| !part.is_empty())
        .fold(folder.to_path_buf(), |whole, part| whole.join(part))
}

/// The files libtorrent keeps the parts of pieces a file left out shares with a file picked in, at the top of a
/// torrent's folder: ".<hash>.parts", by its v1 hash, else the first half of its v2 hash.
pub(super) fn part_file_names(entry: &Entry) -> Vec<String> {
    [
        entry.v1.as_deref(),
        entry.v2.as_deref().and_then(|v2| v2.get(..40)),
    ]
    .into_iter()
    .flatten()
    .map(|hash| format!(".{hash}.parts"))
    .collect()
}

/// What moving a torrent's files takes.
pub(super) struct MoveJob {
    pub from: PathBuf,
    pub to: PathBuf,
    /// The files picked: their paths in the torrent, "/" between their parts, and their sizes.
    pub files: Vec<(String, u64)>,
    /// libtorrent's files of parts of pieces at the top of `from`, which go along when it seeds afterwards, since its
    /// pieces need them, and are deleted otherwise.
    pub part_files: Vec<String>,
    pub keep_part_files: bool,
    /// Other files in its folder that go along: what was unpacked in a torrent's own folder, when a started torrent's
    /// files move to another (`relocating`). Their paths, as `files`', and their sizes.
    pub extras: Vec<(String, u64)>,
    /// A file that isn't there is passed by, rather than stopping the move: a torrent still downloading hasn't all of
    /// them yet.
    pub skip_absent: bool,
}

/// Why a move stopped.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum MoveError {
    /// The app is closing, or the torrent was removed.
    Cancelled,
    /// Why, in a line: a file missing, a drive without room, a file another app holds.
    Failed(String),
}

impl MoveJob {
    /// Moves every file, each by a rename where it can, else copied under a temporary name and renamed: a file already
    /// where it goes (a move stopped partway) is left there. `progress` hears how many bytes are where they go so far.
    /// The folders left empty at `from` are deleted, `from` itself left to the caller.
    pub(super) fn run(
        &self,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(u64),
    ) -> Result<(), MoveError> {
        let mut moved = 0_u64;
        let extras = self.extras.iter().map(|extra| (extra, true));
        for ((path, size), extra) in self.files.iter().map(|file| (file, false)).chain(extras) {
            if cancel.is_cancelled() {
                return Err(MoveError::Cancelled);
            }
            let source = inside(&self.from, path);
            let target = inside(&self.to, path);
            if !source.exists() {
                if target.exists() {
                    moved += size;
                    progress(moved);
                    continue;
                }
                if self.skip_absent || extra {
                    continue;
                }
                return Err(MoveError::Failed(format!(
                    "{} is missing",
                    source.display()
                )));
            }
            let before = moved;
            move_file(&source, &target, cancel, &mut |copied| {
                progress(before + copied);
            })?;
            moved = before + size;
            progress(moved);
            remove_empty_folders(&source, &self.from);
        }
        for name in &self.part_files {
            let source = self.from.join(name);
            if !source.exists() {
                continue;
            }
            if self.keep_part_files {
                move_file(&source, &self.to.join(name), cancel, &mut |_| {})?;
            } else {
                let _ = remove_retrying(&source, cancel);
            }
        }
        Ok(())
    }
}

/// Moves a file: a rename, tried again while the file is in use, else (another drive) copied and renamed.
pub(super) fn move_file(
    source: &Path,
    target: &Path,
    cancel: &CancelToken,
    progress: &mut dyn FnMut(u64),
) -> Result<(), MoveError> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|error| failed(parent, &error))?;
    }
    match retrying(cancel, || fs::rename(source, target)) {
        Ok(()) => Ok(()),
        Err(Retried::Cancelled) => Err(MoveError::Cancelled),
        Err(Retried::Failed(error)) if crosses_drives(&error) => {
            copy_across(source, target, cancel, progress)
        }
        Err(Retried::Failed(error)) => Err(failed(source, &error)),
    }
}

/// A file copied to another drive: under a temporary name beside where it goes, held so no other app opens it, written
/// to the disk, its date kept, then renamed to its name and its source deleted. A copy cancelled or failed is deleted.
fn copy_across(
    source: &Path,
    target: &Path,
    cancel: &CancelToken,
    progress: &mut dyn FnMut(u64),
) -> Result<(), MoveError> {
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temporary = target.with_file_name(format!(".{name}{COPYING_SUFFIX}"));
    let _ = fs::remove_file(&temporary);
    let copied = copy_file(source, &temporary, cancel, progress).and_then(|()| {
        match retrying(cancel, || fs::rename(&temporary, target)) {
            Ok(()) => Ok(()),
            Err(Retried::Cancelled) => Err(MoveError::Cancelled),
            Err(Retried::Failed(error)) => Err(failed(target, &error)),
        }
    });
    if let Err(error) = copied {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    remove_retrying(source, cancel)
}

/// Copies a file's bytes, a chunk at a time, looking between chunks whether it's cancelled.
fn copy_file(
    source: &Path,
    target: &Path,
    cancel: &CancelToken,
    progress: &mut dyn FnMut(u64),
) -> Result<(), MoveError> {
    let mut reader = File::open(source).map_err(|error| failed(source, &error))?;
    let modified = reader
        .metadata()
        .and_then(|metadata| metadata.modified())
        .ok();
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Nobody else opens it, renames it or deletes it while it's written.
        options.share_mode(0);
    }
    let mut writer = options
        .open(target)
        .map_err(|error| failed(target, &error))?;
    let mut buffer = vec![0_u8; COPY_CHUNK];
    let mut copied = 0_u64;
    loop {
        if cancel.is_cancelled() {
            return Err(MoveError::Cancelled);
        }
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(failed(source, &error)),
        };
        writer
            .write_all(&buffer[..read])
            .map_err(|error| failed(target, &error))?;
        copied += read as u64;
        progress(copied);
    }
    // On the disk before its source is deleted.
    writer.sync_all().map_err(|error| failed(target, &error))?;
    if let Some(modified) = modified {
        let _ = writer.set_modified(modified);
    }
    Ok(())
}

/// Deletes a file, tried again while it's in use.
fn remove_retrying(path: &Path, cancel: &CancelToken) -> Result<(), MoveError> {
    match retrying(cancel, || fs::remove_file(path)) {
        Ok(()) => Ok(()),
        Err(Retried::Cancelled) => Err(MoveError::Cancelled),
        Err(Retried::Failed(error)) => Err(failed(path, &error)),
    }
}

/// Why something tried again and again stopped.
pub(super) enum Retried {
    Cancelled,
    Failed(io::Error),
}

/// Does `act` until it works, it fails for another reason than the file being in use, `IN_USE_WAIT` is over, or
/// `cancel` is.
pub(super) fn retrying(
    cancel: &CancelToken,
    mut act: impl FnMut() -> io::Result<()>,
) -> Result<(), Retried> {
    let started = Instant::now();
    loop {
        match act() {
            Ok(()) => return Ok(()),
            Err(error) if in_use(&error) && started.elapsed() < IN_USE_WAIT => {
                if cancel.is_cancelled() {
                    return Err(Retried::Cancelled);
                }
                thread::sleep(IN_USE_RETRY);
            }
            Err(error) => return Err(Retried::Failed(error)),
        }
    }
}

/// Whether an error means the file is open in another program (the engine, a moment after it let go of it): Windows'
/// sharing and lock violations, and the access it refuses to a file mapped in memory.
fn in_use(error: &io::Error) -> bool {
    #[cfg(windows)]
    {
        matches!(error.raw_os_error(), Some(5 | 32 | 33))
    }
    #[cfg(not(windows))]
    {
        let _ = error;
        false
    }
}

/// Whether a rename failed because the file would go to another drive.
fn crosses_drives(error: &io::Error) -> bool {
    // ERROR_NOT_SAME_DEVICE on Windows, EXDEV elsewhere.
    matches!(error.raw_os_error(), Some(code) if code == if cfg!(windows) { 17 } else { 18 })
}

fn failed(path: &Path, error: &io::Error) -> MoveError {
    MoveError::Failed(format!("{}: {error}", path.display()))
}

/// Deletes the folders a file moved out of while they're empty, up to `top`, which stays.
pub(super) fn remove_empty_folders(file: &Path, top: &Path) {
    let mut folder = file.parent();
    while let Some(current) = folder {
        if !within(current, top) || path_key(current) == path_key(top) {
            break;
        }
        if fs::remove_dir(current).is_err() {
            break;
        }
        folder = current.parent();
    }
}

/// A move under way, and how far it's come.
pub(super) struct Mover {
    cancel: CancelToken,
    /// The bytes where they go so far.
    pub(super) moved: u64,
}

impl Mover {
    pub(super) fn cancel(&self) {
        self.cancel.cancel();
    }
}

impl Torrents {
    /// Where a torrent bound for `destination` downloads until finished, as Settings → Torrents says, made now: the
    /// folder apart and the folder it moves into once complete, or the destination and `None` to download straight
    /// into it. By default the folder apart is in the torrent's root folder (`root`, `torrent_root`) when that's on the
    /// destination's drive. A folder apart that can't be made (the top of a drive refused) falls back to the root
    /// folder's, and that one to the destination.
    pub(super) fn unfinished_for(
        &self,
        id: i64,
        destination: &str,
        root: &Path,
    ) -> (String, Option<String>) {
        let settings = self.settings.get();
        let destination_path = Path::new(destination);
        let fallback = root.join(UNFINISHED_FOLDER);
        let candidates = [
            unfinished_folder(&settings.torrents.unfinished, root, destination_path),
            (settings.torrents.unfinished.on && usable(&fallback, destination_path))
                .then_some(fallback),
        ];
        for folder in candidates.into_iter().flatten() {
            match fs::create_dir_all(&folder) {
                Ok(()) => {
                    return (folder.display().to_string(), Some(destination.to_owned()));
                }
                Err(error) => debug_log::write(
                    Area::Torrents,
                    format_args!(
                        "#{id} couldn't make {} for it to download into until finished: {error}",
                        folder.display()
                    ),
                ),
            }
        }
        (destination.to_owned(), None)
    }

    /// Whether a torrent seeds once its files are complete: not when Settings → Torrents says not to seed, nor when a
    /// rule says not to (the rule picked for it first).
    pub(super) fn seeds_once_complete(&self, entry: &Entry, rule: &SeedingSettings) -> bool {
        if rule.until == SeedUntil::NotAtAll {
            return false;
        }
        let Some(video) = video_of(entry) else {
            return true;
        };
        let settings = self.settings.get();
        rules::seeding_rule(
            &settings.rules.list,
            &RuleSubject {
                video: &video,
                preset: None,
                file_types: &settings.file_types,
                known_size: None,
            },
            entry.rule_id.as_deref(),
        )
        .is_none_or(|decided| decided.seed)
    }

    /// Moves a complete torrent's files into its folder on a thread of its own; it's out of the engine already. One
    /// moving already is left to its thread.
    pub(super) fn spawn_move(&self, id: i64) {
        let cancel = CancelToken::new();
        {
            let mut state = lock(&self.state);
            if state.closed || state.moving.contains_key(&id) {
                return;
            }
            state.moving.insert(
                id,
                Mover {
                    cancel: cancel.clone(),
                    moved: 0,
                },
            );
        }
        let me = self.me.clone();
        let spawned = thread::Builder::new()
            .name("torrent-moving".to_owned())
            .spawn(move || {
                if let Some(torrents) = me.upgrade() {
                    torrents.move_files(id, &cancel);
                }
            });
        if spawned.is_err() {
            lock(&self.state).moving.remove(&id);
        }
    }

    /// The torrents saved as moving (the app closed partway, or Undo put one back) move on.
    pub(super) fn resume_moves(&self) {
        let ids: Vec<i64> = lock(&self.state)
            .entries
            .iter()
            .filter(|entry| entry.state == TorrentState::Moving)
            .map(|entry| entry.id)
            .collect();
        for id in ids {
            self.spawn_move(id);
        }
    }

    /// Moves a torrent's files into its folder, then records it in the history and seeds it from there, or finishes
    /// it. Failing, it needs attention, with Try Again; cancelled (the app closing), it moves on at the next start. A
    /// started torrent whose folder or rule changed (`relocating`) goes back to where it was instead, its history entry
    /// following its files.
    fn move_files(&self, id: i64, cancel: &CancelToken) {
        let torrent_settings = self.settings.get().torrents;
        let rule = torrent_settings.seeding;
        let after_seeding = torrent_settings.after_seeding_archives;
        let prepared = {
            let state = lock(&self.state);
            state
                .entries
                .iter()
                .find(|entry| entry.id == id && entry.state == TorrentState::Moving)
                .and_then(|entry| {
                    let from = PathBuf::from(entry.download_folder.as_deref()?);
                    let to = PathBuf::from(entry.move_to.as_deref()?);
                    let then = entry.moving_then;
                    // A torrent that moves before it's complete, or that may seed again, keeps its parts of pieces.
                    let seeds = then.is_some() || self.seeds_once_complete(entry, &rule);
                    let job = MoveJob {
                        from,
                        to,
                        files: entry
                            .files
                            .iter()
                            .flatten()
                            .filter(|file| file.picked)
                            .map(|file| (file.path.clone(), file.size))
                            .collect(),
                        part_files: part_file_names(entry),
                        keep_part_files: seeds,
                        extras: Vec::new(),
                        skip_absent: then.is_some_and(|then| {
                            !matches!(then, TorrentState::Seeding | TorrentState::Finished)
                        }),
                    };
                    let top = then.and_then(|_| super::relocating::top_folder(entry));
                    Some((job, seeds, then, top, shown_name(entry).to_owned()))
                })
        };
        let Some((mut job, seeds, then, top, name)) = prepared else {
            lock(&self.state).moving.remove(&id);
            return;
        };
        if let Some(top) = &top {
            // What else is in its own folder (what was unpacked there) goes along.
            job.extras = super::relocating::extras_in(&job, top);
        }
        debug_log::write(
            Area::Torrents,
            format_args!(
                "#{id} {name}{}: its files move from {} to {}",
                if then.is_some() {
                    ", its folder changed"
                } else {
                    " complete"
                },
                job.from.display(),
                job.to.display()
            ),
        );
        let move_started = debug_log::verbose().then(Instant::now);
        let outcome = self.room_to_move(&job).and_then(|()| {
            job.run(cancel, &mut |moved| {
                if let Some(mover) = lock(&self.state).moving.get_mut(&id) {
                    mover.moved = moved;
                }
                self.notify();
            })
        });
        if let Some(move_started) = move_started {
            debug_log::write_verbose(
                Area::Torrents,
                format_args!(
                    "#{id} {name} move finished ({}) in {}",
                    if outcome.is_ok() { "ok" } else { "err" },
                    debug_log::format_elapsed(move_started.elapsed())
                ),
            );
        }
        if outcome.is_ok()
            && let Some(top) = &top
        {
            // Its own folder, once nothing's left in it.
            let _ = fs::remove_dir(inside(&job.from, top));
        }
        let moved = outcome.is_ok();
        let seeding_started;
        let mut relocated = None;
        {
            let mut state = lock(&self.state);
            state.moving.remove(&id);
            if outcome == Err(MoveError::Cancelled) {
                // Removed, or the app is closing: saved as moving, it moves on at the next start.
                return;
            }
            let Ok(entry) = find(&mut state.entries, id) else {
                return;
            };
            if entry.state != TorrentState::Moving {
                return;
            }
            match outcome {
                Err(MoveError::Failed(detail)) => {
                    debug_log::write(
                        Area::Torrents,
                        format_args!("#{id} {name} couldn't move its files: {detail}"),
                    );
                    entry.state = TorrentState::NeedsAttention;
                    entry.problem = Some(TorrentError::MoveFailed {
                        folder: job.to.display().to_string(),
                        detail,
                    });
                    let _ = self.store.update(entry);
                    seeding_started = false;
                }
                // Handled above.
                Err(MoveError::Cancelled) => return,
                Ok(()) if then.is_some() => {
                    let outcome = self.relocated(&mut state, id, &job.to, &rule);
                    seeding_started = outcome.seeds;
                    relocated = Some(outcome);
                }
                Ok(()) => {
                    entry.download_folder = Some(job.to.display().to_string());
                    entry.move_to = None;
                    debug_log::write(
                        Area::Torrents,
                        format_args!(
                            "#{id} {name} moved into {}{}",
                            job.to.display(),
                            if seeds {
                                ", it seeds from there"
                            } else {
                                ", not to seed"
                            }
                        ),
                    );
                    if seeds {
                        if let Some(index) = state.entries.iter().position(|entry| entry.id == id) {
                            self.start_seeding(&mut state, index, &rule, Instant::now());
                        }
                    } else {
                        entry.state = TorrentState::Finished;
                        if entry.extracted_to.is_some()
                            && after_seeding != crate::settings::AfterUnpacking::Keep
                        {
                            entry.cleanup_pending = true;
                        }
                        let _ = self.store.update(entry);
                    }
                    self.forget_unfinished_folder(&state, &job.from);
                    seeding_started = seeds;
                }
            }
        }
        if let Some(relocated) = relocated {
            self.after_relocating(id, &relocated, &job.from, &job.to);
        } else if moved {
            // Its history entry, with its files where they are now, then its archives.
            self.spawn_finishing(id);
        }
        if seeding_started {
            self.follow();
        }
        self.notify();
    }

    /// Whether the drive a torrent moves to has room for the files still to go there, when they go to another drive
    /// (on the same one, each is only renamed).
    fn room_to_move(&self, job: &MoveJob) -> Result<(), MoveError> {
        if same_drive(&job.from, &job.to) {
            return Ok(());
        }
        let left: u64 = job
            .files
            .iter()
            .chain(&job.extras)
            .filter(|(path, _)| inside(&job.from, path).exists())
            .map(|(_, size)| size)
            .sum();
        let Some(space) = self.disks.free(&job.to) else {
            return Ok(());
        };
        match room::shortfall(&space, left, 0) {
            None => Ok(()),
            Some(short) => Err(MoveError::Failed(format!(
                "{} has {} bytes free, and its files need {}",
                short.drive, short.free, short.needed
            ))),
        }
    }

    /// Deletes Unfinished Torrents once the last torrent in it moved out, so it doesn't stay on a drive empty: only the
    /// folder of that name, never one picked in Settings, and only while it's empty.
    fn forget_unfinished_folder(&self, state: &Contents, folder: &Path) {
        let named = folder.file_name().is_some_and(|name| {
            name.to_string_lossy()
                .eq_ignore_ascii_case(UNFINISHED_FOLDER)
        });
        let picked = self
            .settings
            .get()
            .torrents
            .unfinished
            .folder
            .is_some_and(|picked| path_key(Path::new(&picked)) == path_key(folder));
        let used = state.entries.iter().any(|entry| {
            entry
                .download_folder
                .as_deref()
                .is_some_and(|other| path_key(Path::new(other)) == path_key(folder))
        });
        if named && !picked && !used {
            let _ = fs::remove_dir(folder);
        }
    }

    /// Try Again on a torrent whose files couldn't be moved: it moves them again, those already moved left there.
    pub(super) fn move_again(&self, id: i64) -> Result<(), DownloadError> {
        {
            let mut state = lock(&self.state);
            let entry = find(&mut state.entries, id)?;
            if entry.state != TorrentState::NeedsAttention || entry.move_to.is_none() {
                return Err(DownloadError::WrongState);
            }
            entry.state = TorrentState::Moving;
            entry.problem = None;
            self.store.update(entry)?;
            debug_log::write(
                Area::Torrents,
                format_args!("#{id} {} to be moved again (Try Again)", shown_name(entry)),
            );
        }
        self.spawn_move(id);
        self.notify();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(on: bool, folder: Option<&str>) -> TorrentUnfinishedSettings {
        TorrentUnfinishedSettings {
            on,
            folder: folder.map(str::to_owned),
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_folder_apart_is_on_the_destinations_drive() {
        let downloads = Path::new(r"C:\Users\Me\Downloads\Tsundoku");
        let on = settings(true, None);
        assert_eq!(
            unfinished_folder(
                &on,
                downloads,
                Path::new(r"C:\Users\Me\Downloads\Tsundoku\Torrent")
            ),
            Some(PathBuf::from(
                r"C:\Users\Me\Downloads\Tsundoku\Unfinished Torrents"
            )),
            "the download folder's, on its drive"
        );
        assert_eq!(
            unfinished_folder(&on, downloads, Path::new(r"c:\Media\Films")),
            Some(PathBuf::from(
                r"C:\Users\Me\Downloads\Tsundoku\Unfinished Torrents"
            )),
            "the drive letter in any case"
        );
        assert_eq!(
            unfinished_folder(&on, downloads, Path::new(r"G:\Hydrus Network\Import")),
            Some(PathBuf::from(r"G:\Unfinished Torrents")),
            "at the top of another drive"
        );
        assert_eq!(
            unfinished_folder(&on, downloads, Path::new(r"\\nas\media\Films")),
            Some(PathBuf::from(r"\\nas\media\Unfinished Torrents")),
            "a network share's"
        );
        let picked = settings(true, Some(r"D:\Incoming"));
        assert_eq!(
            unfinished_folder(&picked, downloads, Path::new(r"G:\Hydrus Network\Import")),
            Some(PathBuf::from(r"D:\Incoming")),
            "a folder picked, whatever the drive"
        );
        assert_eq!(
            unfinished_folder(
                &settings(false, Some(r"D:\Incoming")),
                downloads,
                Path::new(r"G:\Import")
            ),
            None,
            "off: straight into its folder"
        );
        assert_eq!(
            unfinished_folder(&picked, downloads, Path::new(r"d:\incoming")),
            None,
            "never its own folder"
        );
        assert_eq!(
            unfinished_folder(&picked, downloads, Path::new(r"D:\Incoming\Films")),
            None,
            "nor a folder holding it"
        );
        assert_eq!(
            unfinished_folder(
                &settings(true, Some(r"G:\Import\Partial")),
                downloads,
                Path::new(r"G:\Import")
            ),
            Some(PathBuf::from(r"G:\Import\Partial")),
            "a folder inside it is apart from its files"
        );
        assert!(same_drive(Path::new(r"C:\a"), Path::new(r"c:\b")));
        assert!(!same_drive(Path::new(r"C:\a"), Path::new(r"D:\a")));
    }

    fn write(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn a_move_takes_each_file_and_goes_on_from_where_it_stopped() {
        let root = tempfile::tempdir().unwrap();
        let from = root.path().join(UNFINISHED_FOLDER);
        let to = root.path().join("Import");
        write(&from.join("Holiday").join("notes.txt"), b"notes");
        write(
            &from.join("Holiday").join("photos").join("beach.jpg"),
            b"beach!!",
        );
        write(&from.join(".abc.parts"), b"parts");
        // A move stopped partway: the first file went already.
        write(&to.join("Holiday").join("a.txt"), b"a");
        let job = MoveJob {
            from: from.clone(),
            to: to.clone(),
            files: vec![
                ("Holiday/a.txt".to_owned(), 1),
                ("Holiday/notes.txt".to_owned(), 5),
                ("Holiday/photos/beach.jpg".to_owned(), 7),
            ],
            part_files: vec![".abc.parts".to_owned(), ".def.parts".to_owned()],
            keep_part_files: true,
            extras: Vec::new(),
            skip_absent: false,
        };
        let mut seen = Vec::new();
        job.run(&CancelToken::new(), &mut |moved| seen.push(moved))
            .unwrap();
        assert_eq!(
            fs::read(to.join("Holiday").join("notes.txt")).unwrap(),
            b"notes"
        );
        assert_eq!(
            fs::read(to.join("Holiday").join("photos").join("beach.jpg")).unwrap(),
            b"beach!!"
        );
        assert_eq!(
            fs::read(to.join(".abc.parts")).unwrap(),
            b"parts",
            "its parts go along to seed"
        );
        assert_eq!(seen.last(), Some(&13));
        assert!(
            !from.join("Holiday").exists(),
            "the folders it left are deleted"
        );
        assert!(from.exists(), "the folder apart is left to the list");

        // A file neither where it was nor where it goes.
        let missing = MoveJob {
            files: vec![("Gone/file.bin".to_owned(), 3)],
            ..job
        };
        assert!(matches!(
            missing.run(&CancelToken::new(), &mut |_| {}),
            Err(MoveError::Failed(why)) if why.contains("file.bin")
        ));
    }

    #[test]
    fn a_torrent_not_seeding_leaves_its_parts_behind_and_a_cancelled_move_stops() {
        let root = tempfile::tempdir().unwrap();
        let from = root.path().join("apart");
        let to = root.path().join("watched");
        write(&from.join("one.mkv"), b"one");
        write(&from.join(".abc.parts"), b"parts");
        let job = MoveJob {
            from: from.clone(),
            to: to.clone(),
            files: vec![("one.mkv".to_owned(), 3)],
            part_files: vec![".abc.parts".to_owned()],
            keep_part_files: false,
            extras: Vec::new(),
            skip_absent: false,
        };
        let cancelled = CancelToken::new();
        cancelled.cancel();
        assert_eq!(job.run(&cancelled, &mut |_| {}), Err(MoveError::Cancelled));
        assert!(
            from.join("one.mkv").exists(),
            "nothing moved once cancelled"
        );
        job.run(&CancelToken::new(), &mut |_| {}).unwrap();
        assert_eq!(fs::read(to.join("one.mkv")).unwrap(), b"one");
        assert!(
            !to.join(".abc.parts").exists(),
            "nothing of it in the watched folder"
        );
        assert!(!from.join(".abc.parts").exists(), "its parts deleted");
    }

    #[test]
    fn a_copy_across_drives_goes_under_a_temporary_name_and_keeps_its_date() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source.bin");
        let target = root.path().join("there").join("film.mkv");
        let bytes: Vec<u8> = (0..(COPY_CHUNK + 1000))
            .map(|at| (at % 251) as u8)
            .collect();
        fs::write(&source, &bytes).unwrap();
        let date = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        File::options()
            .write(true)
            .open(&source)
            .unwrap()
            .set_modified(date)
            .unwrap();
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        // A copy stopped partway, left by a close.
        let temporary = target.with_file_name(format!(".film.mkv{COPYING_SUFFIX}"));
        fs::write(&temporary, b"half").unwrap();
        let mut seen = Vec::new();
        copy_across(&source, &target, &CancelToken::new(), &mut |copied| {
            seen.push(copied)
        })
        .unwrap();
        assert_eq!(fs::read(&target).unwrap(), bytes);
        assert!(!source.exists() && !temporary.exists());
        assert!(seen.len() >= 2, "a chunk at a time: {seen:?}");
        assert_eq!(seen.last(), Some(&(bytes.len() as u64)));
        assert_eq!(fs::metadata(&target).unwrap().modified().unwrap(), date);

        // Cancelled: the copy is deleted, the source stays.
        fs::write(&source, &bytes).unwrap();
        let cancel = CancelToken::new();
        let target = root.path().join("there").join("other.mkv");
        let stopped = copy_across(&source, &target, &cancel, &mut |_| cancel.cancel());
        assert_eq!(stopped, Err(MoveError::Cancelled));
        assert!(source.exists() && !target.exists());
        assert_eq!(
            fs::read_dir(root.path().join("there")).unwrap().count(),
            1,
            "only the first copy"
        );
    }
}
