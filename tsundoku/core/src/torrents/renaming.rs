//! Renames torrents before start, while active in the engine, paused, seeding, or finished.

use std::fs;
use std::path::{Path, PathBuf};

use super::moving::inside;
use super::{TorrentError, TorrentState, Torrents, find, shown_name, video_of};
use crate::debug_log::{self, Area};
use crate::downloads::DownloadError;
use crate::metadata::SharedFile;
use crate::rename::RenameMove;
use crate::rules;
use crate::sync::lock;

/// Rewrites every file path in a torrent according to `new_name`:
/// - single-file torrents rename the file's leaf stem while preserving its extension and any parent directory;
/// - multi-file torrents rename a shared top-level folder in place or group loose files inside a new `<new_name>` folder.
pub(super) fn rewritten_paths(files: &[SharedFile], new_name: &str) -> Vec<String> {
    if files.is_empty() {
        return Vec::new();
    }
    if files.len() == 1 {
        let normalized = files[0].path.replace('\\', "/");
        let rewritten = match normalized.rsplit_once('/') {
            Some((dir, leaf)) => {
                format!("{dir}/{}", crate::rename::apply_stem(leaf, new_name))
            }
            None => crate::rename::apply_stem(&normalized, new_name),
        };
        return vec![rewritten];
    }
    let common_top = common_top_segment(files);
    files
        .iter()
        .map(|file| {
            let normalized = file.path.replace('\\', "/");
            match &common_top {
                Some(top) => {
                    let prefix_len = top.len();
                    let rest = normalized[prefix_len..].trim_start_matches('/');
                    format!("{new_name}/{rest}")
                }
                None => format!("{new_name}/{}", normalized.trim_start_matches('/')),
            }
        })
        .collect()
}

fn common_top_segment(files: &[SharedFile]) -> Option<String> {
    let mut top: Option<String> = None;
    for file in files {
        let normalized = file.path.replace('\\', "/");
        let mut parts = normalized.split('/').filter(|part| !part.is_empty());
        let first = parts.next()?;
        // Need at least one segment below the top folder for it to be a dedicated subfolder.
        parts.next()?;
        match &top {
            None => top = Some(first.to_owned()),
            Some(known) if known.eq_ignore_ascii_case(first) => {}
            Some(_) => return None,
        }
    }
    top
}

struct RenameSnapshot {
    download_folder: PathBuf,
    old_paths: Vec<String>,
    new_paths: Vec<String>,
    in_engine: bool,
    extracted_to: Option<PathBuf>,
    extracted_paths: Vec<String>,
    archives_unpacked: bool,
    history_id: Option<i64>,
}

impl Torrents {
    /// Where renaming a torrent to `new_name` would move it (`RenameMove`), or `None` when it stays: only a torrent
    /// that followed the defaults (the catch-all rule or the torrent folder, with no folder or rule picked for it), once
    /// its new name matches a rule of its own that gives another folder.
    pub fn rename_move(&self, id: i64, new_name: &str) -> Option<RenameMove> {
        let valid = crate::rename::validate_name(new_name).ok()?;
        let entry = {
            let mut state = lock(&self.state);
            find(&mut state.entries, id).ok()?.clone()
        };
        self.rename_move_for(&entry, &valid).map(|(_, shown)| shown)
    }

    /// `rename_move`'s answer for `entry`, with the folder it's in now.
    fn rename_move_for(
        &self,
        entry: &super::Entry,
        new_name: &str,
    ) -> Option<(String, RenameMove)> {
        if entry.folder.is_some() || entry.rule_id.is_some() {
            return None;
        }
        let video = video_of(entry)?;
        let settings = self.settings.get();
        let now = self.destination(&video, None);
        if rules::particular_rule(&settings.rules.list, &now.source).is_some() {
            return None;
        }
        let current = entry.download_folder.clone().unwrap_or(now.folder);
        let mut renamed = video;
        renamed.title = new_name.to_owned();
        let next = self.destination(&renamed, None);
        let rule = rules::particular_rule(&settings.rules.list, &next.source)?;
        (!next.folder.eq_ignore_ascii_case(&current)).then(|| {
            (
                current,
                RenameMove {
                    folder: next.folder,
                    rule_name: rule.name.clone(),
                },
            )
        })
    }

    /// Renames a torrent, its files following its new name's rule when `rename_move` says they would and
    /// `follow_rules` is on: before Start it's placed by its name anyway, so declining keeps it where it was; once
    /// started its files move as when its rule changes (`change_placement`).
    pub fn rename_following(
        &self,
        id: i64,
        new_name: &str,
        follow_rules: bool,
    ) -> Result<(), DownloadError> {
        let valid = crate::rename::validate_name(new_name)
            .map_err(|detail| DownloadError::InvalidName { detail })?;
        let (moving, started) = {
            let mut state = lock(&self.state);
            let entry = find(&mut state.entries, id)?.clone();
            (
                self.rename_move_for(&entry, &valid),
                entry.download_folder.is_some(),
            )
        };
        self.rename(id, &valid)?;
        match moving {
            Some((current, _)) if !started && !follow_rules => {
                let mut state = lock(&self.state);
                let entry = find(&mut state.entries, id)?;
                entry.folder = Some(current);
                self.store.update(entry)?;
                drop(state);
                self.notify();
                Ok(())
            }
            Some(_) if started && follow_rules => self.change_placement(id, |_| {}),
            _ => Ok(()),
        }
    }

    /// Renames a torrent: updates its custom name/file layout in place before start, via libtorrent's live
    /// `rename_file` when active in the engine, or directly on disk when paused/waiting/finished, keeping History in sync.
    pub fn rename(&self, id: i64, new_name: &str) -> Result<(), DownloadError> {
        let valid = crate::rename::validate_name(new_name)
            .map_err(|detail| DownloadError::InvalidName { detail })?;
        let snapshot = {
            let mut state = lock(&self.state);
            if state.closed {
                return Err(DownloadError::WrongState);
            }
            if state.finishing.contains_key(&id)
                || state.moving.contains_key(&id)
                || state.cleaning.contains_key(&id)
                || state.restarting.contains(&id)
            {
                return Err(DownloadError::WrongState);
            }
            let in_engine = state.in_engine.contains(&id);
            let entry = find(&mut state.entries, id)?;
            if matches!(
                entry.state,
                TorrentState::GettingFileList | TorrentState::Moving
            ) {
                return Err(DownloadError::WrongState);
            }
            let files = entry.files.as_mut().ok_or(DownloadError::WrongState)?;
            let old_paths: Vec<String> = files.iter().map(|file| file.path.clone()).collect();
            let new_paths = rewritten_paths(files, &valid);
            if entry.download_folder.is_none() {
                if entry.original_name.is_none() && !entry.name.is_empty() {
                    entry.original_name = Some(entry.name.clone());
                }
                entry.custom_name = Some(valid.clone());
                entry.name = valid;
                for (file, new_path) in files.iter_mut().zip(new_paths) {
                    file.path = new_path;
                }
                self.store.update(entry)?;
                drop(state);
                self.notify();
                return Ok(());
            }

            let download_folder =
                PathBuf::from(entry.download_folder.as_deref().unwrap_or_default());
            check_disk_collisions(&download_folder, &old_paths, &new_paths)?;
            if entry.archives_unpacked
                && let Some(ext_dir) = &entry.extracted_to
            {
                check_extracted_collision(Path::new(ext_dir), &entry.extracted_paths, &valid)?;
            }

            RenameSnapshot {
                download_folder,
                old_paths,
                new_paths,
                in_engine,
                extracted_to: entry.extracted_to.as_ref().map(PathBuf::from),
                extracted_paths: entry.extracted_paths.clone(),
                archives_unpacked: entry.archives_unpacked,
                history_id: entry.history_id,
            }
        };

        if snapshot.in_engine {
            self.engine
                .rename_files(id, &snapshot.new_paths)
                .map_err(|error| DownloadError::Torrent { error })?;
            remove_empty_old_parents(&snapshot.download_folder, &snapshot.old_paths);
            self.keep_resume_data(&[id], false);
        } else {
            rename_disk_paths(
                &snapshot.download_folder,
                &snapshot.old_paths,
                &snapshot.new_paths,
            )?;
        }

        let extracted_update = match (&snapshot.extracted_to, snapshot.archives_unpacked) {
            (Some(ext_dir), true) if !snapshot.extracted_paths.is_empty() => Some(
                rename_extracted_entries(ext_dir, &snapshot.extracted_paths, &valid)?,
            ),
            _ => None,
        };

        let picked_pairs: Vec<(String, String)> = {
            let mut state = lock(&self.state);
            let entry = find(&mut state.entries, id)?;
            if entry.original_name.is_none() && !entry.name.is_empty() {
                entry.original_name = Some(entry.name.clone());
            }
            entry.custom_name = Some(valid.clone());
            entry.name = valid.clone();
            let mut pairs = Vec::new();
            if let Some(files) = entry.files.as_mut() {
                for ((file, old_path), new_path) in files
                    .iter_mut()
                    .zip(&snapshot.old_paths)
                    .zip(&snapshot.new_paths)
                {
                    if file.picked {
                        pairs.push((old_path.clone(), new_path.clone()));
                    }
                    file.path = new_path.clone();
                }
            }
            if let Some((_, ref updated_extracted)) = extracted_update {
                entry.extracted_paths = updated_extracted.clone();
            }
            debug_log::write(
                Area::Torrents,
                format_args!("#{id} {} renamed to {:?}", shown_name(entry), entry.name),
            );
            self.store.update(entry)?;
            pairs
        };

        if let Some(history_id) = snapshot.history_id {
            if let Some((history_moves, _)) = extracted_update {
                for (from, to) in history_moves {
                    let _ = self.history.files_moved(history_id, &from, &to);
                }
            } else {
                for (old_rel, new_rel) in picked_pairs {
                    let from = inside(&snapshot.download_folder, &old_rel);
                    let to = inside(&snapshot.download_folder, &new_rel);
                    if from != to {
                        let _ = self.history.files_moved(history_id, &from, &to);
                    }
                }
            }
            let _ = self.history.rename_video_title(history_id, &valid);
        }

        self.notify();
        Ok(())
    }
}

fn check_disk_collisions(
    root: &Path,
    old_paths: &[String],
    new_paths: &[String],
) -> Result<(), DownloadError> {
    for (old_rel, new_rel) in old_paths.iter().zip(new_paths) {
        let old_abs = inside(root, old_rel);
        let new_abs = inside(root, new_rel);
        if crate::rename::target_collides(&old_abs, &new_abs) {
            return Err(DownloadError::NameTaken {
                path: new_abs.display().to_string(),
            });
        }
    }
    Ok(())
}

fn check_extracted_collision(
    ext_dir: &Path,
    extracted_paths: &[String],
    valid: &str,
) -> Result<(), DownloadError> {
    if extracted_paths.is_empty() {
        return Ok(());
    }
    if extracted_paths.len() == 1 {
        let old_abs = ext_dir.join(&extracted_paths[0]);
        let target_name = if old_abs.is_file() {
            crate::rename::apply_stem(&extracted_paths[0], valid)
        } else {
            valid.to_owned()
        };
        let new_abs = ext_dir.join(target_name);
        if crate::rename::target_collides(&old_abs, &new_abs) {
            return Err(DownloadError::NameTaken {
                path: new_abs.display().to_string(),
            });
        }
    } else {
        let target_dir = ext_dir.join(valid);
        if target_dir.exists() {
            return Err(DownloadError::NameTaken {
                path: target_dir.display().to_string(),
            });
        }
    }
    Ok(())
}

fn rename_disk_paths(
    root: &Path,
    old_paths: &[String],
    new_paths: &[String],
) -> Result<(), DownloadError> {
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (old_rel, new_rel) in old_paths.iter().zip(new_paths) {
        let old_abs = inside(root, old_rel);
        let new_abs = inside(root, new_rel);
        if old_abs == new_abs || !old_abs.exists() {
            continue;
        }
        if let Some(parent) = new_abs.parent()
            && let Err(error) = fs::create_dir_all(parent)
        {
            rollback_disk_moves(&moved);
            return Err(DownloadError::Torrent {
                error: TorrentError::RenameFailed {
                    detail: error.to_string(),
                },
            });
        }
        if let Err(error) = fs::rename(&old_abs, &new_abs) {
            rollback_disk_moves(&moved);
            return Err(DownloadError::Torrent {
                error: TorrentError::RenameFailed {
                    detail: error.to_string(),
                },
            });
        }
        moved.push((old_abs, new_abs));
    }
    remove_empty_old_parents(root, old_paths);
    Ok(())
}

fn rollback_disk_moves(moved: &[(PathBuf, PathBuf)]) {
    for (old_abs, new_abs) in moved.iter().rev() {
        if let Some(parent) = old_abs.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::rename(new_abs, old_abs);
    }
}

fn remove_empty_old_parents(root: &Path, old_paths: &[String]) {
    for old_rel in old_paths {
        let old_abs = inside(root, old_rel);
        let mut current = old_abs.parent();
        while let Some(dir) = current {
            if crate::rename::same_path_ci(dir, root) {
                break;
            }
            if fs::remove_dir(dir).is_err() {
                break;
            }
            current = dir.parent();
        }
    }
}

type ExtractedRenameResult = (Vec<(PathBuf, PathBuf)>, Vec<String>);

fn rename_extracted_entries(
    ext_dir: &Path,
    extracted_paths: &[String],
    valid: &str,
) -> Result<ExtractedRenameResult, DownloadError> {
    if let [single] = extracted_paths {
        let old_abs = ext_dir.join(single);
        if !old_abs.exists() {
            return Ok((Vec::new(), extracted_paths.to_vec()));
        }
        let new_name = if old_abs.is_file() {
            crate::rename::apply_stem(single, valid)
        } else {
            valid.to_owned()
        };
        let new_abs = ext_dir.join(&new_name);
        if old_abs != new_abs {
            fs::rename(&old_abs, &new_abs).map_err(|error| DownloadError::Torrent {
                error: TorrentError::RenameFailed {
                    detail: error.to_string(),
                },
            })?;
        }
        return Ok((vec![(old_abs, new_abs)], vec![new_name]));
    }

    let target_dir = ext_dir.join(valid);
    if target_dir.exists() {
        return Err(DownloadError::NameTaken {
            path: target_dir.display().to_string(),
        });
    }
    fs::create_dir_all(&target_dir).map_err(|error| DownloadError::Torrent {
        error: TorrentError::RenameFailed {
            detail: error.to_string(),
        },
    })?;
    let mut moved = Vec::new();
    for entry in extracted_paths {
        let old_abs = ext_dir.join(entry);
        if !old_abs.exists() {
            continue;
        }
        let new_abs = target_dir.join(entry);
        if let Err(error) = fs::rename(&old_abs, &new_abs) {
            for (orig, dst) in moved.iter().rev() {
                let _ = fs::rename(dst, orig);
            }
            let _ = fs::remove_dir(&target_dir);
            return Err(DownloadError::Torrent {
                error: TorrentError::RenameFailed {
                    detail: error.to_string(),
                },
            });
        }
        moved.push((old_abs, new_abs));
    }
    Ok((moved, vec![valid.to_owned()]))
}
