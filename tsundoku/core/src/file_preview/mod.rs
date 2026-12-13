//! Built-in local file preview service (`TSUN-008`): resolves downloads and torrents strictly by opaque DB/index
//! tokens (never raw paths), inspects formats/codecs/archives/EPUBs, and feeds `preview://` range streaming.

pub mod archive;
pub mod cache;
pub mod classify;
pub mod epub_reader;
pub mod media;
pub mod range;
pub mod text;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;

use crate::cancel::CancelToken;
use crate::downloads::DownloadError;
use crate::history::{History, HistoryError, HistoryFile};
use crate::metadata::PostPreviewImage;
use crate::passwords::KnownPasswords;
use crate::sync::lock;
use crate::tools::ToolManager;
use crate::torrents::Torrents;
use crate::unpack::{self, ArchiveSet, Format};

use self::archive::{ArchiveEntryInfo, PreviewSessions};
use self::cache::PreviewCache;
use self::classify::{
    ArchiveFormat, ComicFormat, PreviewKind, TextFormat, classify_name, classify_path,
};
use self::epub_reader::EpubChapterInfo;
use self::media::TranscodeReason;

/// Maximum inline byte size when reading a ZIP/CBZ entry directly over `preview://`.
const MAX_INLINE_ZIP_STREAM_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum PreviewSource {
    Download {
        #[ts(type = "number")]
        download_id: i64,
        position: Option<u32>,
    },
    Torrent {
        #[ts(type = "number")]
        torrent_id: i64,
        file_index: Option<u32>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PreviewItem {
    pub source: PreviewSource,
    pub name: String,
    #[ts(type = "number | null")]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum PreviewContent {
    Image {
        token: String,
        mime: String,
        needs_prepare: bool,
    },
    Video {
        token: String,
        mime: String,
        needs_prepare: bool,
    },
    Audio {
        token: String,
        mime: String,
        needs_prepare: bool,
    },
    Pdf {
        token: String,
    },
    Text {
        format: TextFormat,
        text: String,
        sanitized_html: Option<String>,
        truncated: bool,
    },
    Epub {
        title: Option<String>,
        author: Option<String>,
        chapters: Vec<EpubChapterInfo>,
    },
    Comic {
        format: ComicFormat,
        page_tokens: Vec<String>,
        page_names: Vec<String>,
        session_token: Option<String>,
    },
    Archive {
        format: ArchiveFormat,
        read_only: bool,
        entries: Vec<ArchiveEntryInfo>,
        session_token: Option<String>,
    },
    Unsupported {
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PreviewDescriptor {
    pub source: PreviewSource,
    pub file_name: String,
    pub extension: String,
    #[ts(type = "number | null")]
    pub size: Option<u64>,
    #[ts(type = "number | null")]
    pub modified_at: Option<i64>,
    pub kind: PreviewKind,
    pub content: PreviewContent,
    pub items: Vec<PreviewItem>,
    pub current_item: usize,
    pub cache_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PreparedPreview {
    pub token: String,
    pub mime: String,
    pub reason: TranscodeReason,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS, Error)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum FilePreviewError {
    #[error("that file isn't available to preview anymore")]
    FileMissing { path: String },
    #[error("not found")]
    NotFound,
    #[error("not ready to preview yet")]
    WrongState,
    #[error("this archive needs a password")]
    ArchivePasswordNeeded { wrong: bool },
    #[error("the archive appears damaged: {detail}")]
    DamagedArchive { detail: String },
    #[error("ffmpeg isn't installed yet — open it in your default app or install Tools → ffmpeg")]
    FfmpegUnavailable,
    #[error("couldn't convert this file for preview: {detail}")]
    TranscodeFailed { detail: String },
    #[error("preview cancelled")]
    Cancelled,
    #[error("this format can't be previewed: {detail}")]
    UnsupportedFormat { detail: String },
    #[error("couldn't read file: {detail}")]
    Io { detail: String },
}

/// Parsed single-segment `preview://localhost/<token>` route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewToken {
    Download {
        download_id: i64,
        position: Option<u32>,
    },
    TorrentPrimary {
        torrent_id: i64,
    },
    TorrentFile {
        torrent_id: i64,
        file_index: u32,
    },
    Cached {
        key: String,
    },
    ArchiveDownloadEntry {
        download_id: i64,
        position: Option<u32>,
        entry_index: u32,
        session: Option<String>,
    },
    ArchiveTorrentEntry {
        torrent_id: i64,
        file_index: Option<u32>,
        entry_index: u32,
        session: Option<String>,
    },
}

impl PreviewToken {
    pub fn for_source(source: &PreviewSource) -> String {
        match source {
            PreviewSource::Download {
                download_id,
                position: Some(pos),
            } => format!("d-{download_id}-{pos}"),
            PreviewSource::Download {
                download_id,
                position: None,
            } => format!("d-{download_id}"),
            PreviewSource::Torrent {
                torrent_id,
                file_index: Some(idx),
            } => format!("t-{torrent_id}-{idx}"),
            PreviewSource::Torrent {
                torrent_id,
                file_index: None,
            } => format!("tp-{torrent_id}"),
        }
    }

    pub fn for_cache_key(key: &str) -> String {
        format!("c-{key}")
    }

    pub fn for_archive_entry(
        source: &PreviewSource,
        entry_index: u32,
        session: Option<&str>,
    ) -> String {
        let base = match source {
            PreviewSource::Download {
                download_id,
                position: Some(pos),
            } => format!("ad-{download_id}-{pos}-{entry_index}"),
            PreviewSource::Download {
                download_id,
                position: None,
            } => format!("adp-{download_id}-{entry_index}"),
            PreviewSource::Torrent {
                torrent_id,
                file_index: Some(idx),
            } => format!("at-{torrent_id}-{idx}-{entry_index}"),
            PreviewSource::Torrent {
                torrent_id,
                file_index: None,
            } => format!("atp-{torrent_id}-{entry_index}"),
        };
        match session {
            Some(tok) => format!("{base}-s-{tok}"),
            None => base,
        }
    }

    pub fn parse(segment: &str) -> Option<Self> {
        let raw = segment.trim_matches('/');
        if raw.is_empty() || raw.contains(['/', '\\', '?']) {
            return None;
        }
        if let Some(key) = raw.strip_prefix("c-") {
            return PreviewCache::is_valid_key(key).then(|| Self::Cached {
                key: key.to_owned(),
            });
        }
        if let Some(rest) = raw.strip_prefix("tp-") {
            return rest
                .parse()
                .ok()
                .map(|torrent_id| Self::TorrentPrimary { torrent_id });
        }
        if let Some(rest) = raw.strip_prefix("d-") {
            return match rest.split_once('-') {
                Some((id, pos)) => Some(Self::Download {
                    download_id: id.parse().ok()?,
                    position: Some(pos.parse().ok()?),
                }),
                None => Some(Self::Download {
                    download_id: rest.parse().ok()?,
                    position: None,
                }),
            };
        }
        if let Some(rest) = raw.strip_prefix("t-") {
            let (id, idx) = rest.split_once('-')?;
            return Some(Self::TorrentFile {
                torrent_id: id.parse().ok()?,
                file_index: idx.parse().ok()?,
            });
        }
        parse_archive_token(raw)
    }
}

fn parse_archive_token(raw: &str) -> Option<PreviewToken> {
    let (head, session) = match raw.split_once("-s-") {
        Some((left, tok)) if archive::is_valid_session_token(tok) => (left, Some(tok.to_owned())),
        Some(_) => return None,
        None => (raw, None),
    };
    if let Some(rest) = head.strip_prefix("ad-") {
        let parts: Vec<&str> = rest.split('-').collect();
        if parts.len() != 3 {
            return None;
        }
        return Some(PreviewToken::ArchiveDownloadEntry {
            download_id: parts[0].parse().ok()?,
            position: Some(parts[1].parse().ok()?),
            entry_index: parts[2].parse().ok()?,
            session,
        });
    }
    if let Some(rest) = head.strip_prefix("adp-") {
        let (id, entry) = rest.split_once('-')?;
        return Some(PreviewToken::ArchiveDownloadEntry {
            download_id: id.parse().ok()?,
            position: None,
            entry_index: entry.parse().ok()?,
            session,
        });
    }
    if let Some(rest) = head.strip_prefix("at-") {
        let parts: Vec<&str> = rest.split('-').collect();
        if parts.len() != 3 {
            return None;
        }
        return Some(PreviewToken::ArchiveTorrentEntry {
            torrent_id: parts[0].parse().ok()?,
            file_index: Some(parts[1].parse().ok()?),
            entry_index: parts[2].parse().ok()?,
            session,
        });
    }
    if let Some(rest) = head.strip_prefix("atp-") {
        let (id, entry) = rest.split_once('-')?;
        return Some(PreviewToken::ArchiveTorrentEntry {
            torrent_id: id.parse().ok()?,
            file_index: None,
            entry_index: entry.parse().ok()?,
            session,
        });
    }
    None
}

pub enum ResolvedStream {
    File { path: PathBuf, mime: String },
    Memory { bytes: Vec<u8>, mime: String },
}

pub struct FilePreviewService {
    history: Arc<History>,
    torrents: Arc<Torrents>,
    tools: Arc<ToolManager>,
    known_passwords: Arc<KnownPasswords>,
    cache: Arc<PreviewCache>,
    sessions: PreviewSessions,
    active_prepares: Mutex<HashMap<String, CancelToken>>,
}

impl FilePreviewService {
    pub fn new(
        cache_folder: PathBuf,
        history: Arc<History>,
        torrents: Arc<Torrents>,
        tools: Arc<ToolManager>,
        known_passwords: Arc<KnownPasswords>,
    ) -> Self {
        Self {
            history,
            torrents,
            tools,
            known_passwords,
            cache: Arc::new(PreviewCache::new(cache_folder)),
            sessions: PreviewSessions::default(),
            active_prepares: Mutex::new(HashMap::new()),
        }
    }

    pub fn inspect(
        &self,
        source: PreviewSource,
        password: Option<String>,
    ) -> Result<PreviewDescriptor, FilePreviewError> {
        let path = self.resolve_source_path(&source)?;
        let siblings = self.sibling_items(&source, &path);
        let token = PreviewToken::for_source(&source);
        self.inspect_file_at(source, &path, &token, password.as_deref(), siblings, None)
    }

    pub fn inspect_archive_entry(
        &self,
        source: PreviewSource,
        entry_index: u32,
        session_token: Option<String>,
    ) -> Result<PreviewDescriptor, FilePreviewError> {
        let archive_path = self.resolve_source_path(&source)?;
        let pw = session_token
            .as_deref()
            .and_then(|tok| self.sessions.password_of(tok));
        let set = ArchiveSet::for_preview(&archive_path).ok_or_else(|| {
            FilePreviewError::UnsupportedFormat {
                detail: "unrecognized archive format".to_owned(),
            }
        })?;
        let (candidates, had_pw) =
            archive::candidate_passwords(pw.as_deref(), &self.known_passwords);
        let listed = unpack::list_entries(&set, &candidates)
            .map_err(|problem| archive::map_unpack_problem(problem, had_pw))?;
        let entry = listed
            .entries
            .into_iter()
            .find(|item| item.index == entry_index)
            .ok_or(FilePreviewError::NotFound)?;
        let effective_pw = pw.or_else(|| {
            listed
                .password_index
                .and_then(|idx| candidates.get(idx - 1).cloned())
        });
        let (cached_path, cache_key) = archive::extract_zip_entry_to_cache(
            &archive_path,
            entry_index,
            &entry.path,
            effective_pw.as_deref(),
            &self.known_passwords,
            &self.cache,
        )?;
        let token = PreviewToken::for_cache_key(&cache_key);
        let entry_name = Path::new(&entry.path)
            .file_name()
            .map_or(entry.path.clone(), |n| n.to_string_lossy().into_owned());
        let mut descriptor = self.inspect_file_at(
            source,
            &cached_path,
            &token,
            None,
            (Vec::new(), 0),
            Some(cache_key),
        )?;
        descriptor.file_name = entry_name;
        Ok(descriptor)
    }

    pub fn prepare_media(
        &self,
        source: PreviewSource,
        cache_key: Option<String>,
    ) -> Result<PreparedPreview, FilePreviewError> {
        let path = match cache_key.as_deref() {
            Some(key) => self.cache.existing(key).ok_or(FilePreviewError::NotFound)?,
            None => self.resolve_source_path(&source)?,
        };
        let classification = classify_path(&path);
        if !classification.needs_ffmpeg {
            let token = match cache_key {
                Some(key) => PreviewToken::for_cache_key(&key),
                None => PreviewToken::for_source(&source),
            };
            return Ok(PreparedPreview {
                token,
                mime: classification.mime.to_owned(),
                reason: TranscodeReason::Native,
            });
        }
        let op_key = cache_key.unwrap_or_else(|| PreviewToken::for_source(&source));
        let cancel = CancelToken::new();
        {
            let mut active = lock(&self.active_prepares);
            if let Some(prev) = active.insert(op_key.clone(), cancel.clone()) {
                prev.cancel();
            }
        }
        let result = media::prepare_cached_media(
            &self.tools,
            &self.cache,
            &path,
            classification.kind,
            &cancel,
        );
        lock(&self.active_prepares).remove(&op_key);
        let (out_key, mime, reason) = result?;
        Ok(PreparedPreview {
            token: PreviewToken::for_cache_key(&out_key),
            mime: mime.to_owned(),
            reason,
        })
    }

    pub fn cancel_prepare(&self, source: PreviewSource, cache_key: Option<String>) {
        let op_key = cache_key.unwrap_or_else(|| PreviewToken::for_source(&source));
        if let Some(cancel) = lock(&self.active_prepares).remove(&op_key) {
            cancel.cancel();
        }
    }

    pub fn read_epub_chapter(
        &self,
        source: PreviewSource,
        cache_key: Option<String>,
        chapter_index: u32,
    ) -> Result<epub_reader::EpubChapterContent, FilePreviewError> {
        let path = match cache_key.as_deref() {
            Some(key) => self.cache.existing(key).ok_or(FilePreviewError::NotFound)?,
            None => self.resolve_source_path(&source)?,
        };
        epub_reader::read_epub_chapter(&path, chapter_index)
    }

    /// Resolves local existing image files belonging to a downloaded item for `MultiImageGallery` (`TSUN-009`).
    pub fn download_preview_images(
        &self,
        download_id: i64,
    ) -> Result<Vec<PostPreviewImage>, FilePreviewError> {
        let files = self
            .history
            .files_of(download_id)
            .map_err(map_history_error)?;
        Ok(preview_images_from_files(download_id, files))
    }

    pub fn resolve_stream(&self, segment: &str) -> Result<ResolvedStream, FilePreviewError> {
        let parsed = PreviewToken::parse(segment).ok_or(FilePreviewError::NotFound)?;
        match parsed {
            PreviewToken::Download {
                download_id,
                position,
            } => {
                let path = self.resolve_source_path(&PreviewSource::Download {
                    download_id,
                    position,
                })?;
                let class = classify_path(&path);
                Ok(ResolvedStream::File {
                    path,
                    mime: class.mime.to_owned(),
                })
            }
            PreviewToken::TorrentPrimary { torrent_id } => {
                let path = self.resolve_source_path(&PreviewSource::Torrent {
                    torrent_id,
                    file_index: None,
                })?;
                let class = classify_path(&path);
                Ok(ResolvedStream::File {
                    path,
                    mime: class.mime.to_owned(),
                })
            }
            PreviewToken::TorrentFile {
                torrent_id,
                file_index,
            } => {
                let path = self.resolve_source_path(&PreviewSource::Torrent {
                    torrent_id,
                    file_index: Some(file_index),
                })?;
                let class = classify_path(&path);
                Ok(ResolvedStream::File {
                    path,
                    mime: class.mime.to_owned(),
                })
            }
            PreviewToken::Cached { key } => {
                let path = self
                    .cache
                    .existing(&key)
                    .ok_or(FilePreviewError::NotFound)?;
                let class = classify_path(&path);
                Ok(ResolvedStream::File {
                    path,
                    mime: class.mime.to_owned(),
                })
            }
            PreviewToken::ArchiveDownloadEntry {
                download_id,
                position,
                entry_index,
                session,
            } => self.stream_zip_entry(
                &PreviewSource::Download {
                    download_id,
                    position,
                },
                entry_index,
                session.as_deref(),
            ),
            PreviewToken::ArchiveTorrentEntry {
                torrent_id,
                file_index,
                entry_index,
                session,
            } => self.stream_zip_entry(
                &PreviewSource::Torrent {
                    torrent_id,
                    file_index,
                },
                entry_index,
                session.as_deref(),
            ),
        }
    }

    fn stream_zip_entry(
        &self,
        source: &PreviewSource,
        entry_index: u32,
        session: Option<&str>,
    ) -> Result<ResolvedStream, FilePreviewError> {
        let path = self.resolve_source_path(source)?;
        let set = ArchiveSet::for_preview(&path).ok_or(FilePreviewError::NotFound)?;
        let pw = session.and_then(|tok| self.sessions.password_of(tok));
        let listed = unpack::list_entries(&set, pw.as_slice())
            .map_err(|problem| archive::map_unpack_problem(problem, pw.is_some()))?;
        let entry = listed
            .entries
            .into_iter()
            .find(|e| e.index == entry_index)
            .ok_or(FilePreviewError::NotFound)?;
        let bytes = unpack::read_zip_entry(
            &set,
            entry_index,
            pw.as_deref(),
            MAX_INLINE_ZIP_STREAM_BYTES,
        )
        .map_err(|problem| archive::map_unpack_problem(problem, pw.is_some()))?;
        let mime = classify_name(&entry.path).mime.to_owned();
        Ok(ResolvedStream::Memory { bytes, mime })
    }

    fn inspect_file_at(
        &self,
        source: PreviewSource,
        path: &Path,
        token: &str,
        explicit_password: Option<&str>,
        (items, current_item): (Vec<PreviewItem>, usize),
        cache_key: Option<String>,
    ) -> Result<PreviewDescriptor, FilePreviewError> {
        if !path.is_file() {
            return Err(FilePreviewError::FileMissing {
                path: path.display().to_string(),
            });
        }
        let meta = std::fs::metadata(path).map_err(|error| FilePreviewError::Io {
            detail: error.to_string(),
        })?;
        let size = Some(meta.len());
        let modified_at = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::SystemTime::UNIX_EPOCH).ok())
            .and_then(|d| i64::try_from(d.as_secs()).ok());
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let class = classify_path(path);

        let content = match class.kind {
            PreviewKind::Image => PreviewContent::Image {
                token: token.to_owned(),
                mime: class.mime.to_owned(),
                needs_prepare: class.needs_ffmpeg,
            },
            PreviewKind::Video => PreviewContent::Video {
                token: token.to_owned(),
                mime: class.mime.to_owned(),
                needs_prepare: class.needs_ffmpeg,
            },
            PreviewKind::Audio => PreviewContent::Audio {
                token: token.to_owned(),
                mime: class.mime.to_owned(),
                needs_prepare: class.needs_ffmpeg,
            },
            PreviewKind::Pdf => PreviewContent::Pdf {
                token: token.to_owned(),
            },
            PreviewKind::Text | PreviewKind::Markdown | PreviewKind::Html => {
                let format = class.text_format.unwrap_or(TextFormat::Plain);
                let decoded =
                    text::read_text_file(path, format).map_err(|error| FilePreviewError::Io {
                        detail: error.to_string(),
                    })?;
                PreviewContent::Text {
                    format,
                    text: decoded.text,
                    sanitized_html: decoded.sanitized_html,
                    truncated: decoded.truncated,
                }
            }
            PreviewKind::Epub => {
                let summary = epub_reader::inspect_epub(path)?;
                PreviewContent::Epub {
                    title: summary.title,
                    author: summary.author,
                    chapters: summary.chapters,
                }
            }
            PreviewKind::Comic => {
                let comic_fmt = class.comic_format.unwrap_or(ComicFormat::Cbz);
                let listed = archive::inspect_archive_set(
                    path,
                    explicit_password,
                    &self.known_passwords,
                    &self.sessions,
                )?;
                if comic_fmt == ComicFormat::Cbz {
                    let mut pages: Vec<_> = listed
                        .entries
                        .iter()
                        .filter(|entry| {
                            !entry.is_dir
                                && !entry.is_symlink
                                && classify_name(&entry.path).kind == PreviewKind::Image
                        })
                        .collect();
                    pages.sort_by(|a, b| archive::natural_cmp(&a.path, &b.path));
                    let session_ref = listed.session_token.as_deref();
                    let page_tokens = pages
                        .iter()
                        .map(|entry| {
                            PreviewToken::for_archive_entry(&source, entry.index, session_ref)
                        })
                        .collect();
                    let page_names = pages.iter().map(|entry| entry.path.clone()).collect();
                    PreviewContent::Comic {
                        format: ComicFormat::Cbz,
                        page_tokens,
                        page_names,
                        session_token: listed.session_token,
                    }
                } else {
                    let pages = archive::extract_cbr_pages(
                        path,
                        &listed,
                        &self.cache,
                        explicit_password,
                        &self.known_passwords,
                    )?;
                    let page_tokens = pages
                        .iter()
                        .map(|(_, key, _, _)| PreviewToken::for_cache_key(key))
                        .collect();
                    let page_names = pages.into_iter().map(|(_, _, _, name)| name).collect();
                    PreviewContent::Comic {
                        format: ComicFormat::Cbr,
                        page_tokens,
                        page_names,
                        session_token: listed.session_token,
                    }
                }
            }
            PreviewKind::Archive => {
                let listed = archive::inspect_archive_set(
                    path,
                    explicit_password,
                    &self.known_passwords,
                    &self.sessions,
                )?;
                let format = match listed.set.format {
                    Format::Zip => ArchiveFormat::Zip,
                    Format::SevenZip => ArchiveFormat::SevenZip,
                    Format::Rar => ArchiveFormat::Rar,
                };
                let read_only = listed.set.format != Format::Zip || cache_key.is_some();
                let entries = listed
                    .entries
                    .iter()
                    .map(|entry| archive::to_entry_info(entry, listed.set.format))
                    .collect();
                PreviewContent::Archive {
                    format,
                    read_only,
                    entries,
                    session_token: listed.session_token,
                }
            }
            PreviewKind::Unsupported => PreviewContent::Unsupported {
                reason: "Built-in preview isn't available for this file type.".to_owned(),
            },
        };

        Ok(PreviewDescriptor {
            source,
            file_name,
            extension,
            size,
            modified_at,
            kind: class.kind,
            content,
            items,
            current_item,
            cache_key,
        })
    }

    pub fn resolve_source_path(&self, source: &PreviewSource) -> Result<PathBuf, FilePreviewError> {
        match source {
            PreviewSource::Download {
                download_id,
                position: Some(pos),
            } => self
                .history
                .file_path(*download_id, *pos)
                .map_err(map_history_error),
            PreviewSource::Download {
                download_id,
                position: None,
            } => self
                .history
                .download_path(*download_id)
                .map_err(map_history_error),
            PreviewSource::Torrent {
                torrent_id,
                file_index: Some(idx),
            } => self
                .torrents
                .file_path_at(*torrent_id, *idx)
                .map_err(map_download_error),
            PreviewSource::Torrent {
                torrent_id,
                file_index: None,
            } => self
                .torrents
                .primary_file_path(*torrent_id)
                .map_err(map_download_error),
        }
    }

    fn sibling_items(
        &self,
        source: &PreviewSource,
        resolved_path: &Path,
    ) -> (Vec<PreviewItem>, usize) {
        match source {
            PreviewSource::Download {
                download_id,
                position,
            } => {
                let Ok(files) = self.history.files_of(*download_id) else {
                    return (Vec::new(), 0);
                };
                let existing: Vec<_> = files.into_iter().filter(|file| file.exists).collect();
                if existing.len() <= 1 {
                    return (Vec::new(), 0);
                }
                let mut current = 0;
                let items = existing
                    .into_iter()
                    .enumerate()
                    .map(|(idx, file)| {
                        let matches_pos = position.is_some_and(|p| p == file.position)
                            || (position.is_none() && Path::new(&file.path) == resolved_path);
                        if matches_pos {
                            current = idx;
                        }
                        PreviewItem {
                            source: PreviewSource::Download {
                                download_id: *download_id,
                                position: Some(file.position),
                            },
                            name: Path::new(&file.path)
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or(file.path),
                            size: file.size.and_then(|s| u64::try_from(s).ok()),
                        }
                    })
                    .collect();
                (items, current)
            }
            PreviewSource::Torrent {
                torrent_id,
                file_index,
            } => {
                let Ok((_, entries)) = self.torrents.preview_entries(*torrent_id) else {
                    return (Vec::new(), 0);
                };
                if entries.len() <= 1 {
                    return (Vec::new(), 0);
                }
                let mut current = 0;
                let items = entries
                    .into_iter()
                    .enumerate()
                    .map(|(idx, entry)| {
                        let item_source = match (entry.history_download, entry.file_index) {
                            (Some((hid, pos)), _) => PreviewSource::Download {
                                download_id: hid,
                                position: Some(pos),
                            },
                            (None, Some(fi)) => PreviewSource::Torrent {
                                torrent_id: *torrent_id,
                                file_index: Some(fi),
                            },
                            (None, None) => source.clone(),
                        };
                        let matches = file_index.is_some_and(|fi| entry.file_index == Some(fi))
                            || (file_index.is_none() && entry.path == resolved_path);
                        if matches {
                            current = idx;
                        }
                        PreviewItem {
                            source: item_source,
                            name: entry
                                .path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                            size: entry.size,
                        }
                    })
                    .collect();
                (items, current)
            }
        }
    }
}

fn preview_images_from_files(download_id: i64, files: Vec<HistoryFile>) -> Vec<PostPreviewImage> {
    files
        .into_iter()
        .filter(|file| {
            file.exists && classify_path(Path::new(&file.path)).kind == PreviewKind::Image
        })
        .map(|file| {
            let name = Path::new(&file.path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned());
            PostPreviewImage {
                name,
                remote_url: None,
                local_token: Some(PreviewToken::for_source(&PreviewSource::Download {
                    download_id,
                    position: Some(file.position),
                })),
                video: false,
                position: Some(file.position),
            }
        })
        .collect()
}

fn map_history_error(error: HistoryError) -> FilePreviewError {
    match error {
        HistoryError::FileMissing { path } => FilePreviewError::FileMissing { path },
        HistoryError::NotFound => FilePreviewError::NotFound,
        other => FilePreviewError::Io {
            detail: other.to_string(),
        },
    }
}

fn map_download_error(error: DownloadError) -> FilePreviewError {
    match error {
        DownloadError::NotFound => FilePreviewError::NotFound,
        DownloadError::WrongState => FilePreviewError::WrongState,
        DownloadError::Torrent {
            error: crate::torrents::TorrentError::FilesMissing { detail, .. },
        } => FilePreviewError::FileMissing { path: detail },
        other => FilePreviewError::Io {
            detail: other.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_token_round_trips_and_rejects_path_traversal() {
        let download_tok = PreviewToken::for_source(&PreviewSource::Download {
            download_id: 42,
            position: Some(3),
        });
        assert_eq!(download_tok, "d-42-3");
        assert_eq!(
            PreviewToken::parse(&download_tok),
            Some(PreviewToken::Download {
                download_id: 42,
                position: Some(3)
            })
        );

        let archive_tok = PreviewToken::for_archive_entry(
            &PreviewSource::Torrent {
                torrent_id: 7,
                file_index: Some(1),
            },
            5,
            Some("00000001deadbeef"),
        );
        assert_eq!(archive_tok, "at-7-1-5-s-00000001deadbeef");
        assert_eq!(
            PreviewToken::parse(&archive_tok),
            Some(PreviewToken::ArchiveTorrentEntry {
                torrent_id: 7,
                file_index: Some(1),
                entry_index: 5,
                session: Some("00000001deadbeef".to_owned()),
            })
        );

        assert_eq!(PreviewToken::parse("d-1/../etc/passwd"), None);
        assert_eq!(PreviewToken::parse("c-../secret.jpg"), None);
        assert_eq!(PreviewToken::parse("C:\\Windows\\win.ini"), None);
    }

    #[test]
    fn download_preview_images_filters_existing_images_by_position() {
        let images = preview_images_from_files(
            12,
            vec![
                HistoryFile {
                    position: 0,
                    path: "01.png".to_owned(),
                    size: Some(3),
                    exists: true,
                },
                HistoryFile {
                    position: 1,
                    path: "02.mp4".to_owned(),
                    size: Some(3),
                    exists: true,
                },
                HistoryFile {
                    position: 2,
                    path: "03.jpg".to_owned(),
                    size: Some(3),
                    exists: false,
                },
                HistoryFile {
                    position: 3,
                    path: "04.webp".to_owned(),
                    size: Some(4),
                    exists: true,
                },
            ],
        );
        assert_eq!(
            images,
            [
                PostPreviewImage {
                    name: Some("01.png".to_owned()),
                    remote_url: None,
                    local_token: Some("d-12-0".to_owned()),
                    video: false,
                    position: Some(0),
                },
                PostPreviewImage {
                    name: Some("04.webp".to_owned()),
                    remote_url: None,
                    local_token: Some("d-12-3".to_owned()),
                    video: false,
                    position: Some(3),
                },
            ]
        );
    }
}
