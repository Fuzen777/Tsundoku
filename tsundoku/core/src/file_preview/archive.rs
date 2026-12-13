//! Archive inspection, natural comic page sorting, ZIP/CBZ single-entry streaming, CBR comic batch extraction,
//! nested archive entry inspection, and opaque in-memory session storage for archive passwords.

use std::cmp::Ordering;
use std::collections::hash_map::RandomState;
use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

use serde::Serialize;
use ts_rs::TS;

use crate::passwords::KnownPasswords;
use crate::sync::lock;
use crate::unpack::{self, ArchiveEntry, ArchiveSet, Format, UnpackProblem};

use super::cache::PreviewCache;
use super::classify::{PreviewKind, classify_name};

const MAX_SESSIONS: usize = 64;
const MAX_PREVIEW_ENTRY_BYTES: u64 = 128 * 1024 * 1024;
static SESSION_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ArchiveEntryInfo {
    pub index: u32,
    pub path: String,
    #[ts(type = "number")]
    pub size: u64,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub kind: PreviewKind,
    pub extractable: bool,
}

#[derive(Default)]
pub struct PreviewSessions {
    inner: Mutex<SessionStore>,
}

#[derive(Default)]
struct SessionStore {
    passwords: HashMap<String, String>,
    order: VecDeque<String>,
}

impl PreviewSessions {
    pub fn store_password(&self, password: &str) -> String {
        let token = next_session_token();
        let mut guard = lock(&self.inner);
        guard.passwords.insert(token.clone(), password.to_owned());
        guard.order.push_back(token.clone());
        while guard.order.len() > MAX_SESSIONS {
            if let Some(evicted) = guard.order.pop_front() {
                guard.passwords.remove(&evicted);
            }
        }
        token
    }

    pub fn password_of(&self, token: &str) -> Option<String> {
        if !is_valid_session_token(token) {
            return None;
        }
        lock(&self.inner).passwords.get(token).cloned()
    }
}

pub fn is_valid_session_token(token: &str) -> bool {
    !token.is_empty() && token.len() <= 40 && token.bytes().all(|b| b.is_ascii_hexdigit())
}

fn next_session_token() -> String {
    let seq = SESSION_COUNTER.fetch_add(1, AtomicOrdering::Relaxed);
    let rand_a = RandomState::new().build_hasher().finish();
    let rand_b = RandomState::new().build_hasher().finish();
    format!("{seq:08x}{rand_a:016x}{rand_b:08x}")
}

/// ASCII natural comparison for comic filenames (`page2.jpg` < `page10.jpg`), case-insensitive.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut ia = 0;
    let mut ib = 0;
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    while ia < ab.len() && ib < bb.len() {
        let ca = ab[ia];
        let cb = bb[ib];
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let start_a = ia;
            while ia < ab.len() && ab[ia].is_ascii_digit() {
                ia += 1;
            }
            let start_b = ib;
            while ib < bb.len() && bb[ib].is_ascii_digit() {
                ib += 1;
            }
            let num_a = a[start_a..ia].trim_start_matches('0');
            let num_b = b[start_b..ib].trim_start_matches('0');
            match num_a.len().cmp(&num_b.len()).then_with(|| num_a.cmp(num_b)) {
                Ordering::Equal => {
                    // Fewer leading zeros first if equal value.
                    let ord = (ia - start_a).cmp(&(ib - start_b));
                    if ord != Ordering::Equal {
                        return ord;
                    }
                }
                ord => return ord,
            }
        } else {
            let la = ca.to_ascii_lowercase();
            let lb = cb.to_ascii_lowercase();
            if la != lb {
                return la.cmp(&lb);
            }
            ia += 1;
            ib += 1;
        }
    }
    ab.len().cmp(&bb.len())
}

pub fn candidate_passwords(
    explicit_password: Option<&str>,
    known: &KnownPasswords,
) -> (Vec<String>, bool) {
    let mut candidates = Vec::new();
    let mut had_explicit = false;
    if let Some(pw) = explicit_password.filter(|s| !s.is_empty()) {
        candidates.push(pw.to_owned());
        had_explicit = true;
    }
    let archive_passwords = known.for_archive("", &[]);
    for pw in archive_passwords.passwords {
        if !pw.is_empty() && !candidates.contains(&pw) {
            candidates.push(pw);
        }
    }
    (candidates, had_explicit)
}

pub struct ListedArchive {
    pub set: ArchiveSet,
    pub entries: Vec<ArchiveEntry>,
    pub matched_password: Option<String>,
    pub session_token: Option<String>,
}

pub fn inspect_archive_set(
    archive_path: &Path,
    explicit_password: Option<&str>,
    known: &KnownPasswords,
    sessions: &PreviewSessions,
) -> Result<ListedArchive, super::FilePreviewError> {
    let set = ArchiveSet::for_preview(archive_path).ok_or_else(|| {
        super::FilePreviewError::UnsupportedFormat {
            detail: "unrecognized archive extension".to_owned(),
        }
    })?;
    let (candidates, had_explicit) = candidate_passwords(explicit_password, known);
    match unpack::list_entries(&set, &candidates) {
        Ok(listed) => {
            let matched_password = listed
                .password_index
                .and_then(|idx| candidates.get(idx - 1).cloned());
            let session_token = matched_password
                .as_deref()
                .map(|pw| sessions.store_password(pw));
            Ok(ListedArchive {
                set,
                entries: listed.entries,
                matched_password,
                session_token,
            })
        }
        Err(problem) => Err(map_unpack_problem(problem, had_explicit)),
    }
}

pub fn to_entry_info(entry: &ArchiveEntry, archive_format: Format) -> ArchiveEntryInfo {
    let kind = if entry.is_dir || entry.is_symlink {
        PreviewKind::Unsupported
    } else {
        classify_name(&entry.path).kind
    };
    ArchiveEntryInfo {
        index: entry.index,
        path: entry.path.clone(),
        size: entry.size,
        is_dir: entry.is_dir,
        is_symlink: entry.is_symlink,
        kind,
        extractable: archive_format == Format::Zip && !entry.is_dir && !entry.is_symlink,
    }
}

/// Extracts RAR/CBR image entries in one sequential pass into `PreviewCache` returning `(entry_index, cache_key, mime, name)`.
pub fn extract_cbr_pages(
    archive_path: &Path,
    listed: &ListedArchive,
    cache: &PreviewCache,
    explicit_password: Option<&str>,
    known: &KnownPasswords,
) -> Result<Vec<(u32, String, String, String)>, super::FilePreviewError> {
    let mut image_entries: Vec<&ArchiveEntry> = listed
        .entries
        .iter()
        .filter(|entry| {
            !entry.is_dir
                && !entry.is_symlink
                && classify_name(&entry.path).kind == PreviewKind::Image
        })
        .collect();
    image_entries.sort_by(|a, b| natural_cmp(&a.path, &b.path));
    if image_entries.is_empty() {
        return Ok(Vec::new());
    }

    let mut page_keys = Vec::with_capacity(image_entries.len());
    let mut missing_indices = Vec::new();
    let mut cache_keys_by_index: HashMap<u32, (String, &'static str, String)> = HashMap::new();
    for entry in &image_entries {
        let ext = Path::new(&entry.path)
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| e.len() <= 8 && e.bytes().all(|b| b.is_ascii_alphanumeric()))
            .map(str::to_ascii_lowercase)
            .unwrap_or_else(|| "jpg".to_owned());
        let key =
            PreviewCache::key_for_file(archive_path, &format!("cbr-page-{}", entry.index), &ext);
        let mime = classify_name(&entry.path).mime;
        if cache.existing(&key).is_none() {
            missing_indices.push(entry.index);
        }
        cache_keys_by_index.insert(entry.index, (key.clone(), mime, entry.path.clone()));
        page_keys.push((entry.index, key, mime.to_owned(), entry.path.clone()));
    }

    if !missing_indices.is_empty() {
        let scratch_dir = cache
            .folder()
            .join(format!("cbr-tmp-{}", next_session_token()));
        let mut pw_candidates = Vec::new();
        if let Some(pw) = listed.matched_password.as_ref() {
            pw_candidates.push(Some(pw.clone()));
        } else {
            pw_candidates.push(None);
            let (all, _) = candidate_passwords(explicit_password, known);
            for pw in all {
                pw_candidates.push(Some(pw));
            }
        }
        let mut extracted_ok = None;
        let mut last_err = None;
        let mut tried = 0_u32;
        for pw in &pw_candidates {
            match unpack::extract_rar_entries_to(
                &listed.set,
                &missing_indices,
                pw.as_deref(),
                &scratch_dir,
            ) {
                Ok(map) => {
                    extracted_ok = Some(map);
                    break;
                }
                Err(
                    problem @ (UnpackProblem::NeedsPassword | UnpackProblem::WrongPassword { .. }),
                ) => {
                    if pw.is_some() {
                        tried += 1;
                    }
                    last_err = Some(problem);
                }
                Err(problem) => {
                    let _ = std::fs::remove_dir_all(&scratch_dir);
                    return Err(map_unpack_problem(problem, explicit_password.is_some()));
                }
            }
        }
        let Some(extracted) = extracted_ok else {
            let _ = std::fs::remove_dir_all(&scratch_dir);
            let problem = if tried > 0 {
                UnpackProblem::WrongPassword { tried }
            } else {
                last_err.unwrap_or(UnpackProblem::NeedsPassword)
            };
            return Err(map_unpack_problem(problem, explicit_password.is_some()));
        };
        for (idx, temp_file) in extracted {
            if let Some((cache_key, _, _)) = cache_keys_by_index.get(&idx) {
                let _ = cache.commit_part(&temp_file, cache_key);
            }
        }
        let _ = std::fs::remove_dir_all(&scratch_dir);
    }

    Ok(page_keys)
}

/// Extracts a single ZIP/CBZ entry into `PreviewCache` and returns its cached file path + key.
pub fn extract_zip_entry_to_cache(
    archive_path: &Path,
    entry_index: u32,
    entry_path: &str,
    password: Option<&str>,
    known: &KnownPasswords,
    cache: &PreviewCache,
) -> Result<(PathBuf, String), super::FilePreviewError> {
    let set = ArchiveSet::for_preview(archive_path).ok_or_else(|| {
        super::FilePreviewError::UnsupportedFormat {
            detail: "unsupported archive".to_owned(),
        }
    })?;
    if set.format != Format::Zip {
        return Err(super::FilePreviewError::UnsupportedFormat {
            detail: "reading entries inside this archive format requires extracting it first"
                .to_owned(),
        });
    }
    let ext = Path::new(entry_path)
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| e.len() <= 8 && e.bytes().all(|b| b.is_ascii_alphanumeric()))
        .map(str::to_ascii_lowercase)
        .unwrap_or_else(|| "bin".to_owned());
    let key = PreviewCache::key_for_file(archive_path, &format!("zip-entry-{entry_index}"), &ext);
    if let Some(existing) = cache.existing(&key) {
        return Ok((existing, key));
    }
    let dest = cache
        .path_for(&key)
        .ok_or_else(|| super::FilePreviewError::Io {
            detail: "invalid cache key".to_owned(),
        })?;
    let mut passwords: Vec<Option<String>> = vec![password.map(str::to_owned)];
    if password.is_none() {
        for candidate in known.for_archive("", &[]).passwords {
            passwords.push(Some(candidate));
        }
    }
    for pw in passwords {
        match unpack::extract_zip_entry_to(&set, entry_index, pw.as_deref(), &dest) {
            Ok(written) if written <= MAX_PREVIEW_ENTRY_BYTES => {
                cache.prune_if_needed();
                return Ok((dest, key));
            }
            Ok(_) => {
                let _ = std::fs::remove_file(&dest);
                return Err(super::FilePreviewError::UnsupportedFormat {
                    detail: "archive entry is too large to preview directly".to_owned(),
                });
            }
            Err(UnpackProblem::NeedsPassword | UnpackProblem::WrongPassword { .. }) => continue,
            Err(problem) => return Err(map_unpack_problem(problem, password.is_some())),
        }
    }
    Err(super::FilePreviewError::ArchivePasswordNeeded {
        wrong: password.is_some(),
    })
}

pub fn map_unpack_problem(
    problem: UnpackProblem,
    explicit_password_supplied: bool,
) -> super::FilePreviewError {
    match problem {
        UnpackProblem::NeedsPassword => super::FilePreviewError::ArchivePasswordNeeded {
            wrong: explicit_password_supplied,
        },
        UnpackProblem::WrongPassword { .. } => {
            super::FilePreviewError::ArchivePasswordNeeded { wrong: true }
        }
        other => super::FilePreviewError::DamagedArchive {
            detail: other.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_sort_orders_comic_pages_numerically() {
        let mut pages = ["page10.jpg", "page2.jpg", "page01.jpg", "cover.png"];
        pages.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            pages,
            ["cover.png", "page01.jpg", "page2.jpg", "page10.jpg"]
        );
    }
}
