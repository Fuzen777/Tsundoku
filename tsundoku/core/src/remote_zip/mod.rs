//! Peeking and selectively downloading entries from remote HTTP(S) `.zip`, `.7z`, and `.rar` archives via HTTP
//! `Range` requests (`TSUN-130`, `TSUN-163`).
//!
//! Privacy: request headers and cookies stay in memory only and are stripped on cross-origin or HTTPS→HTTP redirects.

pub(crate) mod rar;
pub(crate) mod sevenz;

use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

use regex::Regex;
use reqwest::StatusCode;
use reqwest::blocking::Client;
use reqwest::header::{
    ACCEPT_ENCODING, ACCEPT_RANGES, CONTENT_RANGE, COOKIE, HeaderMap, HeaderValue, LOCATION, RANGE,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use zip::result::ZipError;
use zip::{CompressionMethod, ZipArchive};

use crate::browser::look;
use crate::cancel::CancelToken;
use crate::downloads::DownloadError;
use crate::hosts;
use crate::metadata::{DirectDetails, FileContents, PreviewError, SharedFile, VideoInfo};
use crate::unpack::files::{from_local_time, safe_relative};

/// Covers the maximum 65,535-byte EOCD comment, 22-byte EOCD record, 20-byte ZIP64 locator, and ZIP64 EOCD record.
pub const TAIL_PROBE_BYTES: u64 = 65_557;
/// Maximum Central Directory size fetched during remote `.zip` inspection.
pub const MAX_CENTRAL_DIRECTORY_BYTES: u64 = 4 * 1024 * 1024;
/// Extra tolerance when deciding whether to fetch `[header_start, next_offset)` directly vs probing the 30-byte LFH.
const LFH_TOLERANCE_BYTES: u64 = 4096 + 32;
/// Copy buffer used when decompressing a streamed entry from its `.part` file.
const DECOMPRESS_BUFFER_BYTES: usize = 256 * 1024;
/// Minimum End of Central Directory record length.
const EOCD_MIN_LEN: usize = 22;
/// ZIP signatures (little-endian).
const EOCD_SIG: u32 = 0x0605_4b50;
const ZIP64_LOCATOR_SIG: u32 = 0x0706_4b50;
const ZIP64_EOCD_SIG: u32 = 0x0606_4b50;
const LFH_SIG: u32 = 0x0403_4b50;
const ZIP64_LOCATOR_LEN: usize = 20;
const ZIP64_EOCD_MIN_LEN: usize = 56;
const LFH_FIXED_LEN: u64 = 30;

/// Why inspecting a remote archive fell back to downloading the whole archive normally.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum RemoteZipFallback {
    RangeNotSupported,
    Encrypted,
    UnsupportedCompression,
    UnsafePath,
    CentralDirectoryTooLarge,
    MultiPart,
    Empty,
    InvalidArchive,
    Network,
}

/// Supported single-file remote archive formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteArchiveFormat {
    Zip,
    SevenZip,
    Rar,
}

impl RemoteZipFallback {
    /// Permanent fallbacks mark the link as no longer inspectable so users are not prompted repeatedly.
    pub fn is_permanent(self) -> bool {
        !matches!(self, Self::Network)
    }
}

/// Answer from inspecting a remote direct `.zip` archive's Central Directory.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum RemoteZipInspectOutcome {
    Inspected { video: Box<VideoInfo> },
    Fallback { reason: RemoteZipFallback },
}

/// Internal error used while probing/fetching the Central Directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PeekError {
    Cancelled,
    AuthRequired(u16),
    Fallback(RemoteZipFallback),
}

/// One file entry parsed from a remote `.zip` Central Directory without reading its local file header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RemoteZipEntry {
    pub index: usize,
    pub path: String,
    pub uncompressed_size: u64,
    pub compressed_size: u64,
    pub header_start: u64,
    /// Smallest offset strictly greater than `header_start` among all entries' `header_start` values and `cd_offset`.
    pub next_offset: u64,
    pub raw_name_len: u64,
}

impl RemoteZipEntry {
    /// Whether `[header_start, next_offset)` is tight enough to fetch in one Range request without probing the LFH.
    pub fn uses_direct_span(&self) -> bool {
        let span = self.next_offset.saturating_sub(self.header_start);
        let expected = LFH_FIXED_LEN
            .saturating_add(self.raw_name_len)
            .saturating_add(self.compressed_size)
            .saturating_add(LFH_TOLERANCE_BYTES);
        span > 0 && span <= expected
    }
}

/// Parsed Central Directory index and in-memory tail/CD byte chunks for a remote `.zip`.
#[derive(Debug, Clone)]
pub(crate) struct RemoteZipIndex {
    pub archive_size: u64,
    pub chunks: Vec<(u64, Vec<u8>)>,
    pub entries: Vec<RemoteZipEntry>,
}

/// Whether HTTP response headers advertise byte-range support (`Accept-Ranges: bytes`).
pub fn accept_ranges_bytes(headers: &HeaderMap) -> bool {
    headers
        .get_all(ACCEPT_RANGES)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|token| token.trim().eq_ignore_ascii_case("bytes"))
}

static RAR_PART_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^.+\.part\d{1,4}\.rar$").expect("valid pattern"));
static RAR_OLD_PART_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^.+\.[rs]\d{2}$").expect("valid pattern"));
static SPLIT_PIECE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^.+\.(7z|zip)\.\d{3,4}$").expect("valid pattern"));
static ZIP_SPAN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^.+\.z\d{2}$").expect("valid pattern"));

/// Whether a filename belongs to a multi-part / split archive volume that cannot be peeked remotely.
pub fn is_multipart_archive_name(file_name: &str) -> bool {
    let trimmed = file_name.trim();
    RAR_PART_RE.is_match(trimmed)
        || RAR_OLD_PART_RE.is_match(trimmed)
        || SPLIT_PIECE_RE.is_match(trimmed)
        || ZIP_SPAN_RE.is_match(trimmed)
}

fn last_url_segment(raw_url: &str) -> Option<String> {
    let parsed = look::web_address(raw_url)?;
    let segment = parsed.path_segments()?.rfind(|seg| !seg.is_empty())?;
    Some(hosts::percent_decode(segment))
}

/// Whether a URL's final path segment names a multi-part archive volume.
pub fn is_multipart_url(raw_url: &str) -> bool {
    last_url_segment(raw_url).is_some_and(|name| is_multipart_archive_name(&name))
}

/// Detects a supported single-file remote archive format from its filename or MIME type.
/// Multi-part archive names always return `None`.
pub fn detect_format(file_name: &str, media_type: &str) -> Option<RemoteArchiveFormat> {
    if is_multipart_archive_name(file_name) {
        return None;
    }
    let lower = file_name.trim().to_ascii_lowercase();
    if lower.ends_with(".zip") {
        return Some(RemoteArchiveFormat::Zip);
    }
    if lower.ends_with(".7z") {
        return Some(RemoteArchiveFormat::SevenZip);
    }
    if lower.ends_with(".rar") {
        return Some(RemoteArchiveFormat::Rar);
    }
    let mime = media_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    match mime.as_str() {
        "application/zip" | "application/x-zip-compressed" => Some(RemoteArchiveFormat::Zip),
        "application/x-7z-compressed" => Some(RemoteArchiveFormat::SevenZip),
        "application/vnd.rar" | "application/x-rar-compressed" | "application/x-rar" => {
            Some(RemoteArchiveFormat::Rar)
        }
        _ => None,
    }
}

/// Detects a supported single-file remote archive format from a URL's final path segment.
pub fn detect_format_from_url(url: &str) -> Option<RemoteArchiveFormat> {
    let segment = last_url_segment(url)?;
    detect_format(&segment, "")
}

/// Whether a direct HTTP file looks like a supported single-file remote archive (`.zip`, `.7z`, `.rar`).
pub fn is_archive_candidate(file_name: &str, media_type: &str) -> bool {
    detect_format(file_name, media_type).is_some()
}

/// Compatibility helper checking whether a direct HTTP file is a remote archive candidate.
pub fn is_zip_candidate(file_name: &str, media_type: &str) -> bool {
    is_archive_candidate(file_name, media_type)
}

/// Parses `Content-Range: bytes <start>-<end>/<total>` and returns `(start, end, total)`.
pub(crate) fn parse_content_range(value: &str) -> Option<(u64, u64, u64)> {
    let rest = value.trim().strip_prefix("bytes ")?;
    let (span, total_str) = rest.split_once('/')?;
    let (start_str, end_str) = span.split_once('-')?;
    let start = start_str.trim().parse::<u64>().ok()?;
    let end = end_str.trim().parse::<u64>().ok()?;
    let total = total_str.trim().parse::<u64>().ok()?;
    (start <= end && end < total).then_some((start, end, total))
}

/// Inspects a direct `.zip`, `.7z`, or `.rar` `VideoInfo` in place using HTTP `Range` requests,
/// populating `shared_files` on success.
pub fn inspect_video(
    video: &mut VideoInfo,
    cookie_header: Option<&str>,
    cancel: &CancelToken,
) -> Result<RemoteZipInspectOutcome, PreviewError> {
    if cancel.is_cancelled() {
        return Err(PreviewError::Cancelled);
    }
    if is_multipart_archive_name(&video.title) || is_multipart_url(&video.url) {
        mark_uninspectable(video);
        return Ok(RemoteZipInspectOutcome::Fallback {
            reason: RemoteZipFallback::MultiPart,
        });
    }
    let Some(archive_size) = video
        .direct
        .as_ref()
        .and_then(|direct| direct.archive_size)
        .or_else(|| video.files.map(|files| files.bytes))
        .filter(|&size| size > 0)
    else {
        mark_uninspectable(video);
        return Ok(RemoteZipInspectOutcome::Fallback {
            reason: RemoteZipFallback::RangeNotSupported,
        });
    };
    let client = look::client().map_err(|error| PreviewError::Network {
        detail: error.to_string(),
    })?;
    let mut headers = HeaderMap::new();
    headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    if let Some(cookie) = cookie_header.filter(|cookie| !cookie.is_empty())
        && let Ok(mut value) = HeaderValue::from_str(cookie)
    {
        value.set_sensitive(true);
        headers.insert(COOKIE, value);
    }
    let format = detect_format(&video.title, "")
        .or_else(|| detect_format_from_url(&video.url))
        .unwrap_or(RemoteArchiveFormat::Zip);

    let inspected = match format {
        RemoteArchiveFormat::Zip => {
            fetch_index_with_headers(&client, &video.url, &headers, Some(archive_size), cancel).map(
                |index| {
                    let entries = index
                        .entries
                        .into_iter()
                        .map(|entry| SharedFile {
                            path: entry.path,
                            size: entry.uncompressed_size,
                            picked: true,
                            thumbnail_url: None,
                        })
                        .collect();
                    (index.archive_size, entries, true)
                },
            )
        }
        RemoteArchiveFormat::SevenZip => sevenz::fetch_index_with_headers(
            &client,
            &video.url,
            &headers,
            Some(archive_size),
            cancel,
        )
        .map(|index| {
            let entries = index
                .entries
                .into_iter()
                .map(|entry| SharedFile {
                    path: entry.path,
                    size: entry.uncompressed_size,
                    picked: true,
                    thumbnail_url: None,
                })
                .collect();
            (index.archive_size, entries, index.selectable)
        }),
        RemoteArchiveFormat::Rar => {
            rar::fetch_index_with_headers(&client, &video.url, &headers, Some(archive_size), cancel)
                .map(|index| {
                    let entries = index
                        .entries
                        .into_iter()
                        .map(|entry| SharedFile {
                            path: entry.path,
                            size: entry.uncompressed_size,
                            picked: true,
                            thumbnail_url: None,
                        })
                        .collect();
                    (index.archive_size, entries, index.selectable)
                })
        }
    };

    match inspected {
        Ok((confirmed_size, shared_files, selectable)) => {
            apply_entries_to_video(video, confirmed_size, shared_files, selectable);
            Ok(RemoteZipInspectOutcome::Inspected {
                video: Box::new(video.clone()),
            })
        }
        Err(PeekError::Cancelled) => Err(PreviewError::Cancelled),
        Err(PeekError::AuthRequired(_)) => Ok(RemoteZipInspectOutcome::Fallback {
            reason: RemoteZipFallback::RangeNotSupported,
        }),
        Err(PeekError::Fallback(reason)) => {
            if reason.is_permanent() {
                mark_uninspectable(video);
            }
            Ok(RemoteZipInspectOutcome::Fallback { reason })
        }
    }
}

fn mark_uninspectable(video: &mut VideoInfo) {
    if let Some(direct) = &mut video.direct {
        direct.remote_zip_inspectable = false;
    }
}

fn apply_entries_to_video(
    video: &mut VideoInfo,
    archive_size: u64,
    shared_files: Vec<SharedFile>,
    selectable: bool,
) {
    let total_uncompressed: u64 = shared_files
        .iter()
        .fold(0u64, |acc, entry| acc.saturating_add(entry.size));
    let count = u32::try_from(shared_files.len()).unwrap_or(u32::MAX);
    video.shared_files = shared_files;
    video.files = Some(FileContents {
        count,
        bytes: total_uncompressed,
    });
    let direct = video.direct.get_or_insert_with(DirectDetails::default);
    direct.archive_size = Some(archive_size);
    direct.remote_zip_inspectable = true;
    direct.remote_zip_inspected = true;
    direct.remote_archive_selectable = Some(selectable);
}

/// Fetches the tail EOCD/ZIP64 and Central Directory of `url` using strict HTTP `Range` requests.
pub(crate) fn fetch_index_with_headers(
    client: &Client,
    url: &str,
    headers: &HeaderMap,
    expected_total: Option<u64>,
    cancel: &CancelToken,
) -> Result<RemoteZipIndex, PeekError> {
    let total = expected_total
        .filter(|&size| size >= EOCD_MIN_LEN as u64)
        .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
    let tail_len = total.min(TAIL_PROBE_BYTES);
    let tail_start = total - tail_len;
    let (tail, confirmed_total) = fetch_range(
        client,
        url,
        headers,
        tail_start,
        total - 1,
        Some(total),
        cancel,
    )?;

    let mut chunks = vec![(tail_start, tail)];
    let (cd_offset, cd_size) =
        locate_central_directory(client, url, headers, confirmed_total, &mut chunks, cancel)?;
    if cd_size > MAX_CENTRAL_DIRECTORY_BYTES {
        return Err(PeekError::Fallback(
            RemoteZipFallback::CentralDirectoryTooLarge,
        ));
    }
    let cd_end = cd_offset
        .checked_add(cd_size)
        .filter(|&end| end <= confirmed_total)
        .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;

    if cd_size > 0 {
        let missing_ranges = missing_subranges(cd_offset, cd_end, &chunks);
        for (start, end_exclusive) in missing_ranges {
            let (slice, _) = fetch_range(
                client,
                url,
                headers,
                start,
                end_exclusive - 1,
                Some(confirmed_total),
                cancel,
            )?;
            insert_chunk(&mut chunks, start, slice);
        }
    }

    let entries = parse_central_directory(confirmed_total, cd_offset, &chunks)?;
    Ok(RemoteZipIndex {
        archive_size: confirmed_total,
        chunks,
        entries,
    })
}

/// Performs a strict single-range HTTP `GET` request, verifying `206 Partial Content`, exact `Content-Range`, and
/// exact returned body length while stripping credentials on cross-origin redirects.
pub(crate) fn fetch_range(
    client: &Client,
    raw_url: &str,
    base_headers: &HeaderMap,
    start: u64,
    end: u64,
    expected_total: Option<u64>,
    cancel: &CancelToken,
) -> Result<(Vec<u8>, u64), PeekError> {
    fetch_range_with_timeout(
        client,
        raw_url,
        base_headers,
        start,
        end,
        expected_total,
        cancel,
        None,
    )
}

/// Like [`fetch_range`], applying an optional per-request timeout.
#[expect(
    clippy::too_many_arguments,
    reason = "single strict HTTP Range fetch helper with optional deadline timeout"
)]
pub(crate) fn fetch_range_with_timeout(
    client: &Client,
    raw_url: &str,
    base_headers: &HeaderMap,
    start: u64,
    end: u64,
    expected_total: Option<u64>,
    cancel: &CancelToken,
    timeout: Option<Duration>,
) -> Result<(Vec<u8>, u64), PeekError> {
    if start > end {
        return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
    }
    let expected_len = end
        .checked_sub(start)
        .and_then(|diff| diff.checked_add(1))
        .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
    let mut headers = base_headers.clone();
    headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    let range_header = HeaderValue::from_str(&format!("bytes={start}-{end}"))
        .map_err(|_| PeekError::Fallback(RemoteZipFallback::RangeNotSupported))?;
    headers.insert(RANGE, range_header);

    let Some(mut url) = look::web_address(raw_url) else {
        return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
    };

    for hop in 0..=look::REDIRECTS_AT_MOST {
        if cancel.is_cancelled() {
            return Err(PeekError::Cancelled);
        }
        let mut request = client.get(url.clone()).headers(headers.clone());
        if let Some(limit) = timeout {
            if limit.is_zero() {
                return Err(PeekError::Fallback(RemoteZipFallback::Network));
            }
            request = request.timeout(limit);
        }
        let mut response = request
            .send()
            .map_err(|_| PeekError::Fallback(RemoteZipFallback::Network))?;
        let status = response.status();
        if look::is_redirect(status) {
            let next = response
                .headers()
                .get(LOCATION)
                .and_then(|location| location.to_str().ok())
                .and_then(|location| url.join(location).ok())
                .filter(look::is_web);
            drop(response);
            let Some(next) = next.filter(|_| hop < look::REDIRECTS_AT_MOST) else {
                return Err(PeekError::Fallback(RemoteZipFallback::Network));
            };
            if !look::keeps_credentials(&url, &next) {
                for name in &look::CREDENTIALS {
                    headers.remove(name);
                }
            }
            url = next;
            continue;
        }
        if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
            return Err(PeekError::AuthRequired(status.as_u16()));
        }
        if status != StatusCode::PARTIAL_CONTENT {
            return Err(PeekError::Fallback(RemoteZipFallback::RangeNotSupported));
        }
        let content_range = response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|value| value.to_str().ok())
            .and_then(parse_content_range)
            .ok_or(PeekError::Fallback(RemoteZipFallback::RangeNotSupported))?;
        let (actual_start, actual_end, total) = content_range;
        if actual_start != start
            || actual_end != end
            || expected_total.is_some_and(|expected| expected != total)
        {
            return Err(PeekError::Fallback(RemoteZipFallback::RangeNotSupported));
        }
        let capacity = usize::try_from(expected_len).unwrap_or(0);
        let mut data = Vec::with_capacity(capacity);
        let mut buf = [0u8; 16 * 1024];
        loop {
            if cancel.is_cancelled() {
                return Err(PeekError::Cancelled);
            }
            let read = response
                .read(&mut buf)
                .map_err(|_| PeekError::Fallback(RemoteZipFallback::Network))?;
            if read == 0 {
                break;
            }
            if data.len() as u64 + read as u64 > expected_len {
                return Err(PeekError::Fallback(RemoteZipFallback::RangeNotSupported));
            }
            data.extend_from_slice(&buf[..read]);
        }
        if data.len() as u64 != expected_len {
            return Err(PeekError::Fallback(RemoteZipFallback::RangeNotSupported));
        }
        return Ok((data, total));
    }
    Err(PeekError::Fallback(RemoteZipFallback::Network))
}

/// Fetches a single entry's exact end offset by reading its 30-byte Local File Header when the gap between adjacent
/// entries exceeds `LFH_TOLERANCE_BYTES` (sparse or padded archives).
pub(crate) fn fetch_exact_entry_end(
    client: &Client,
    url: &str,
    headers: &HeaderMap,
    archive_size: u64,
    entry: &RemoteZipEntry,
    cancel: &CancelToken,
) -> Result<u64, PeekError> {
    let header_end = entry
        .header_start
        .checked_add(LFH_FIXED_LEN - 1)
        .filter(|&end| end < archive_size)
        .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
    let (lfh, _) = fetch_range(
        client,
        url,
        headers,
        entry.header_start,
        header_end,
        Some(archive_size),
        cancel,
    )?;
    if lfh.len() < LFH_FIXED_LEN as usize || read_u32_le(&lfh, 0) != LFH_SIG {
        return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
    }
    let name_len = u64::from(read_u16_le(&lfh, 26));
    let extra_len = u64::from(read_u16_le(&lfh, 28));
    let exact_end = entry
        .header_start
        .checked_add(LFH_FIXED_LEN)
        .and_then(|value| value.checked_add(name_len))
        .and_then(|value| value.checked_add(extra_len))
        .and_then(|value| value.checked_add(entry.compressed_size))
        .filter(|&end| end <= entry.next_offset && end <= archive_size)
        .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
    Ok(exact_end)
}

/// Decompresses a single entry from its downloaded `[header_start, header_start + entry_len)` `.part` file into
/// `dest_part` using a file-backed `Read + Seek` window (zero `unsafe`, constant RAM regardless of entry size).
pub(crate) fn extract_entry_from_part(
    index: &RemoteZipIndex,
    entry: &RemoteZipEntry,
    part_path: &Path,
    entry_len: u64,
    dest_part: &Path,
    cancel: &CancelToken,
) -> Result<Option<SystemTime>, DownloadError> {
    let part_file = File::open(part_path).map_err(|error| DownloadError::Folder {
        path: part_path.display().to_string(),
        detail: error.to_string(),
    })?;
    let window = FileBackedWindowReader {
        total_len: index.archive_size,
        position: 0,
        entry_start: entry.header_start,
        entry_len,
        entry_file: part_file,
        chunks: &index.chunks,
    };
    let mut archive = ZipArchive::new(window).map_err(|error| map_zip_error(error, &entry.path))?;
    let mut file = archive
        .by_index(entry.index)
        .map_err(|error| map_zip_error(error, &entry.path))?;
    let modified = file.last_modified().and_then(|dt| {
        from_local_time(
            dt.year(),
            u16::from(dt.month()),
            u16::from(dt.day()),
            u16::from(dt.hour()),
            u16::from(dt.minute()),
            u16::from(dt.second()),
        )
    });
    let mut out = File::create(dest_part).map_err(|error| DownloadError::Folder {
        path: dest_part.display().to_string(),
        detail: error.to_string(),
    })?;
    let mut buffer = vec![0u8; DECOMPRESS_BUFFER_BYTES];
    loop {
        if cancel.is_cancelled() {
            let _ = std::fs::remove_file(dest_part);
            return Err(DownloadError::YtDlp {
                error: PreviewError::Cancelled,
            });
        }
        let read = match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => {
                let _ = std::fs::remove_file(dest_part);
                return Err(if error.kind() == io::ErrorKind::InvalidData {
                    DownloadError::Damaged {
                        file: entry.path.clone(),
                    }
                } else {
                    DownloadError::Folder {
                        path: dest_part.display().to_string(),
                        detail: error.to_string(),
                    }
                });
            }
        };
        if let Err(error) = out.write_all(&buffer[..read]) {
            let _ = std::fs::remove_file(dest_part);
            return Err(DownloadError::Folder {
                path: dest_part.display().to_string(),
                detail: error.to_string(),
            });
        }
    }
    if let Err(error) = out.flush() {
        let _ = std::fs::remove_file(dest_part);
        return Err(DownloadError::Folder {
            path: dest_part.display().to_string(),
            detail: error.to_string(),
        });
    }
    Ok(modified)
}

fn map_zip_error(error: ZipError, path: &str) -> DownloadError {
    match error {
        ZipError::InvalidArchive(_)
        | ZipError::UnsupportedArchive(_)
        | ZipError::InvalidPassword
        | ZipError::FileNotFound => DownloadError::Damaged {
            file: path.to_owned(),
        },
        ZipError::Io(io_err) => DownloadError::Folder {
            path: path.to_owned(),
            detail: io_err.to_string(),
        },
        _ => DownloadError::Damaged {
            file: path.to_owned(),
        },
    }
}

fn locate_central_directory(
    client: &Client,
    url: &str,
    headers: &HeaderMap,
    archive_size: u64,
    chunks: &mut Vec<(u64, Vec<u8>)>,
    cancel: &CancelToken,
) -> Result<(u64, u64), PeekError> {
    let (tail_start, tail) = chunks
        .last()
        .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
    let tail_start = *tail_start;
    if tail.len() < EOCD_MIN_LEN {
        return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
    }

    let mut found_eocd = None;
    for pos in (0..=tail.len() - EOCD_MIN_LEN).rev() {
        if read_u32_le(tail, pos) == EOCD_SIG {
            let comment_len = usize::from(read_u16_le(tail, pos + 20));
            if pos + EOCD_MIN_LEN + comment_len == tail.len() {
                found_eocd = Some(pos);
                break;
            }
        }
    }
    let eocd_pos = found_eocd.ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
    let disk_number = read_u16_le(tail, eocd_pos + 4);
    let cd_start_disk = read_u16_le(tail, eocd_pos + 6);
    if disk_number != 0 || cd_start_disk != 0 {
        return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
    }
    let entries_this_disk = read_u16_le(tail, eocd_pos + 8);
    let entries_total = read_u16_le(tail, eocd_pos + 10);
    let cd_size_32 = read_u32_le(tail, eocd_pos + 12);
    let cd_offset_32 = read_u32_le(tail, eocd_pos + 16);

    let needs_zip64 = entries_this_disk == u16::MAX
        || entries_total == u16::MAX
        || cd_size_32 == u32::MAX
        || cd_offset_32 == u32::MAX;

    if !needs_zip64 {
        return Ok((u64::from(cd_offset_32), u64::from(cd_size_32)));
    }

    let locator_offset = (tail_start + eocd_pos as u64)
        .checked_sub(ZIP64_LOCATOR_LEN as u64)
        .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
    ensure_range_loaded(
        client,
        url,
        headers,
        archive_size,
        chunks,
        locator_offset,
        locator_offset + ZIP64_LOCATOR_LEN as u64,
        cancel,
    )?;
    let mut locator = [0u8; ZIP64_LOCATOR_LEN];
    read_from_chunks(chunks, locator_offset, &mut locator)?;
    if read_u32_le(&locator, 0) != ZIP64_LOCATOR_SIG {
        return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
    }
    let total_disks = read_u32_le(&locator, 16);
    let z64_start_disk = read_u32_le(&locator, 4);
    if total_disks > 1 || z64_start_disk != 0 {
        return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
    }
    let z64_offset = read_u64_le(&locator, 8);
    let z64_end = z64_offset
        .checked_add(ZIP64_EOCD_MIN_LEN as u64)
        .filter(|&end| end <= archive_size)
        .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
    let z64_fetch_end = z64_offset
        .saturating_add(1024)
        .min(archive_size)
        .max(z64_end);
    ensure_range_loaded(
        client,
        url,
        headers,
        archive_size,
        chunks,
        z64_offset,
        z64_fetch_end,
        cancel,
    )?;
    let mut z64 = [0u8; ZIP64_EOCD_MIN_LEN];
    read_from_chunks(chunks, z64_offset, &mut z64)?;
    if read_u32_le(&z64, 0) != ZIP64_EOCD_SIG {
        return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
    }
    let z64_disk = read_u32_le(&z64, 16);
    let z64_cd_disk = read_u32_le(&z64, 20);
    if z64_disk != 0 || z64_cd_disk != 0 {
        return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
    }
    let cd_size = read_u64_le(&z64, 40);
    let cd_offset = read_u64_le(&z64, 48);
    Ok((cd_offset, cd_size))
}

#[expect(
    clippy::too_many_arguments,
    reason = "single helper fetching missing ZIP64 metadata bytes into existing chunk cache"
)]
fn ensure_range_loaded(
    client: &Client,
    url: &str,
    headers: &HeaderMap,
    archive_size: u64,
    chunks: &mut Vec<(u64, Vec<u8>)>,
    start: u64,
    end_exclusive: u64,
    cancel: &CancelToken,
) -> Result<(), PeekError> {
    for (miss_start, miss_end) in missing_subranges(start, end_exclusive, chunks) {
        let (slice, _) = fetch_range(
            client,
            url,
            headers,
            miss_start,
            miss_end - 1,
            Some(archive_size),
            cancel,
        )?;
        insert_chunk(chunks, miss_start, slice);
    }
    Ok(())
}

fn parse_central_directory(
    archive_size: u64,
    cd_offset: u64,
    chunks: &[(u64, Vec<u8>)],
) -> Result<Vec<RemoteZipEntry>, PeekError> {
    let reader = WindowedZipReader {
        total_len: archive_size,
        position: 0,
        chunks,
    };
    let archive = ZipArchive::new(reader)
        .map_err(|_| PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;

    struct RawEntry {
        index: usize,
        path: String,
        uncompressed_size: u64,
        compressed_size: u64,
        header_start: u64,
        raw_name_len: u64,
    }

    let mut boundaries: Vec<u64> = Vec::with_capacity(archive.len() + 1);
    boundaries.push(cd_offset);
    let mut raw_entries: Vec<RawEntry> = Vec::new();
    let mut seen_paths: HashSet<String> = HashSet::new();

    for index in 0..archive.len() {
        let entry = archive
            .by_index_data(index)
            .map_err(|_| PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
        boundaries.push(entry.header_start());

        let name = entry
            .name()
            .map_err(|_| PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
        if is_unsafe_archive_path(&name) {
            return Err(PeekError::Fallback(RemoteZipFallback::UnsafePath));
        }
        if entry.is_dir() || entry.is_symlink() {
            continue;
        }
        if entry.encrypted() {
            return Err(PeekError::Fallback(RemoteZipFallback::Encrypted));
        }
        if !is_supported_compression(entry.compression()) {
            return Err(PeekError::Fallback(
                RemoteZipFallback::UnsupportedCompression,
            ));
        }
        let path = normalize_archive_path(&name)?;
        if !seen_paths.insert(path.clone()) {
            return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
        }
        raw_entries.push(RawEntry {
            index,
            path,
            uncompressed_size: entry.size(),
            compressed_size: entry.compressed_size(),
            header_start: entry.header_start(),
            raw_name_len: entry.name_raw().len() as u64,
        });
    }

    if raw_entries.is_empty() {
        return Err(PeekError::Fallback(RemoteZipFallback::Empty));
    }

    boundaries.sort_unstable();
    boundaries.dedup();

    let mut entries = Vec::with_capacity(raw_entries.len());
    for raw in raw_entries {
        let pos = boundaries.partition_point(|&offset| offset <= raw.header_start);
        let next_offset = boundaries.get(pos).copied().unwrap_or(cd_offset);
        if next_offset <= raw.header_start || next_offset > archive_size {
            return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
        }
        entries.push(RemoteZipEntry {
            index: raw.index,
            path: raw.path,
            uncompressed_size: raw.uncompressed_size,
            compressed_size: raw.compressed_size,
            header_start: raw.header_start,
            next_offset,
            raw_name_len: raw.raw_name_len,
        });
    }
    Ok(entries)
}

pub(crate) fn is_unsafe_archive_path(name: &str) -> bool {
    if name.contains('\0') || name.starts_with('/') || name.starts_with('\\') {
        return true;
    }
    let bytes = name.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return true;
    }
    name.split(['/', '\\']).any(|segment| segment == "..")
}

/// Validates and normalizes an archive entry path to `/`-separated safe components.
pub(crate) fn normalize_archive_path(name: &str) -> Result<String, PeekError> {
    if is_unsafe_archive_path(name) {
        return Err(PeekError::Fallback(RemoteZipFallback::UnsafePath));
    }
    let Some(relative) = safe_relative(name) else {
        return Err(PeekError::Fallback(RemoteZipFallback::UnsafePath));
    };
    Ok(relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/"))
}

/// Standard IEEE CRC-32 (`0xEDB8_8320`) used for 7z Start Header and RAR4/RAR5 header verification.
pub(crate) fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn is_supported_compression(method: CompressionMethod) -> bool {
    matches!(
        method,
        CompressionMethod::Stored
            | CompressionMethod::Deflated
            | CompressionMethod::Deflate64
            | CompressionMethod::Bzip2
            | CompressionMethod::Lzma
            | CompressionMethod::Ppmd
            | CompressionMethod::Xz
    )
}

pub(crate) fn missing_subranges(
    start: u64,
    end_exclusive: u64,
    chunks: &[(u64, Vec<u8>)],
) -> Vec<(u64, u64)> {
    let mut missing = Vec::new();
    let mut cursor = start;
    for (chunk_start, data) in chunks {
        let chunk_end = chunk_start.saturating_add(data.len() as u64);
        if chunk_end <= cursor {
            continue;
        }
        if *chunk_start >= end_exclusive {
            break;
        }
        if *chunk_start > cursor {
            missing.push((cursor, (*chunk_start).min(end_exclusive)));
        }
        cursor = cursor.max(chunk_end);
        if cursor >= end_exclusive {
            break;
        }
    }
    if cursor < end_exclusive {
        missing.push((cursor, end_exclusive));
    }
    missing
}

pub(crate) fn insert_chunk(chunks: &mut Vec<(u64, Vec<u8>)>, start: u64, data: Vec<u8>) {
    if data.is_empty() {
        return;
    }
    chunks.push((start, data));
    chunks.sort_by_key(|(offset, _)| *offset);
    let mut merged: Vec<(u64, Vec<u8>)> = Vec::with_capacity(chunks.len());
    for (offset, bytes) in chunks.drain(..) {
        if let Some((prev_offset, prev_bytes)) = merged.last_mut() {
            let prev_end = prev_offset.saturating_add(prev_bytes.len() as u64);
            if offset <= prev_end {
                let overlap = (prev_end - offset) as usize;
                if overlap < bytes.len() {
                    prev_bytes.extend_from_slice(&bytes[overlap..]);
                }
                continue;
            }
        }
        merged.push((offset, bytes));
    }
    *chunks = merged;
}

pub(crate) fn read_from_chunks(
    chunks: &[(u64, Vec<u8>)],
    position: u64,
    out: &mut [u8],
) -> Result<(), PeekError> {
    let mut copied = 0usize;
    while copied < out.len() {
        let offset = position + copied as u64;
        let Some((chunk_start, data)) = chunks.iter().find(|(start, bytes)| {
            let end = start.saturating_add(bytes.len() as u64);
            offset >= *start && offset < end
        }) else {
            return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
        };
        let local = (offset - *chunk_start) as usize;
        let take = (out.len() - copied).min(data.len() - local);
        out[copied..copied + take].copy_from_slice(&data[local..local + take]);
        copied += take;
    }
    Ok(())
}

pub(crate) fn read_u16_le(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

pub(crate) fn read_u32_le(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

pub(crate) fn read_u64_le(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
        bytes[offset + 4],
        bytes[offset + 5],
        bytes[offset + 6],
        bytes[offset + 7],
    ])
}

pub(crate) fn seek_virtual(position: &mut u64, total_len: u64, pos: SeekFrom) -> io::Result<u64> {
    let next = match pos {
        SeekFrom::Start(offset) => Some(offset),
        SeekFrom::End(delta) => total_len.checked_add_signed(delta),
        SeekFrom::Current(delta) => position.checked_add_signed(delta),
    }
    .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek before start of archive"))?;
    *position = next;
    Ok(next)
}

pub(crate) fn read_chunks_at(
    chunks: &[(u64, Vec<u8>)],
    position: u64,
    buf: &mut [u8],
) -> io::Result<usize> {
    let Some((chunk_start, data)) = chunks.iter().find(|(start, bytes)| {
        let end = start.saturating_add(bytes.len() as u64);
        position >= *start && position < end
    }) else {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "byte range not cached in remote zip window",
        ));
    };
    let local = (position - *chunk_start) as usize;
    let take = buf.len().min(data.len() - local);
    buf[..take].copy_from_slice(&data[local..local + take]);
    Ok(take)
}

/// In-memory `Read + Seek` window over cached EOCD/CD chunks so `ZipArchive::new` never issues network I/O.
struct WindowedZipReader<'a> {
    total_len: u64,
    position: u64,
    chunks: &'a [(u64, Vec<u8>)],
}

impl Read for WindowedZipReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.total_len || buf.is_empty() {
            return Ok(0);
        }
        let max_len = (self.total_len - self.position).min(buf.len() as u64) as usize;
        let read = read_chunks_at(self.chunks, self.position, &mut buf[..max_len])?;
        self.position += read as u64;
        Ok(read)
    }
}

impl Seek for WindowedZipReader<'_> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        seek_virtual(&mut self.position, self.total_len, pos)
    }
}

/// `Read + Seek` view serving one entry's streamed `.part` file at `[entry_start, entry_start + entry_len)` and
/// cached EOCD/CD chunks everywhere else.
struct FileBackedWindowReader<'a> {
    total_len: u64,
    position: u64,
    entry_start: u64,
    entry_len: u64,
    entry_file: File,
    chunks: &'a [(u64, Vec<u8>)],
}

impl Read for FileBackedWindowReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.total_len || buf.is_empty() {
            return Ok(0);
        }
        let entry_end = self.entry_start.saturating_add(self.entry_len);
        let max_len = (self.total_len - self.position).min(buf.len() as u64) as usize;
        if self.position >= self.entry_start && self.position < entry_end {
            let local = self.position - self.entry_start;
            let allowed = (entry_end - self.position).min(max_len as u64) as usize;
            self.entry_file.seek(SeekFrom::Start(local))?;
            let read = self.entry_file.read(&mut buf[..allowed])?;
            self.position += read as u64;
            return Ok(read);
        }
        let read = read_chunks_at(self.chunks, self.position, &mut buf[..max_len])?;
        self.position += read as u64;
        Ok(read)
    }
}

impl Seek for FileBackedWindowReader<'_> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        seek_virtual(&mut self.position, self.total_len, pos)
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;
    use crate::hosts::test_server::{Reply, TestServer};

    pub(crate) fn make_range_server(bytes: Vec<u8>) -> (TestServer, Arc<AtomicU64>) {
        let served = Arc::new(AtomicU64::new(0));
        let counter = Arc::clone(&served);
        let server = TestServer::start(move |request| {
            let Some(range) = request.header("range") else {
                counter.fetch_add(bytes.len() as u64, Ordering::SeqCst);
                return Reply::new(200, bytes.clone())
                    .with("Content-Type", "application/zip")
                    .with("Accept-Ranges", "bytes");
            };
            let Some(span) = range.strip_prefix("bytes=") else {
                return Reply::new(416, "bad range");
            };
            let Some((s, e)) = span.split_once('-') else {
                return Reply::new(416, "bad range");
            };
            let Ok(start) = s.parse::<usize>() else {
                return Reply::new(416, "bad range");
            };
            let end = e
                .parse::<usize>()
                .unwrap_or(bytes.len().saturating_sub(1))
                .min(bytes.len().saturating_sub(1));
            if start > end || start >= bytes.len() {
                return Reply::new(416, "range not satisfiable");
            }
            let slice = bytes[start..=end].to_vec();
            counter.fetch_add(slice.len() as u64, Ordering::SeqCst);
            Reply::new(206, slice)
                .with("Content-Type", "application/zip")
                .with("Accept-Ranges", "bytes")
                .with(
                    "Content-Range",
                    format!("bytes {start}-{end}/{}", bytes.len()),
                )
        });
        (server, served)
    }

    fn build_zip(build: impl FnOnce(&mut ZipWriter<Cursor<Vec<u8>>>)) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        build(&mut writer);
        writer.finish().unwrap().into_inner()
    }

    fn base_video(url: String, size: u64) -> VideoInfo {
        VideoInfo {
            site: "127.0.0.1".to_owned(),
            site_name: "127.0.0.1".to_owned(),
            video_id: "zip-1".to_owned(),
            url,
            title: "bundle.zip".to_owned(),
            uploader: None,
            account: None,
            duration_seconds: None,
            upload_date: None,
            thumbnail_url: None,
            best_height: None,
            post: None,
            files: Some(FileContents {
                count: 1,
                bytes: size,
            }),
            post_files: Vec::new(),
            shared_files: Vec::new(),
            playlist: None,
            tags: Vec::new(),
            pixiv: None,
            fanbox: None,
            links: Vec::new(),
            trackers: Vec::new(),
            direct: Some(DirectDetails {
                archive_size: Some(size),
                remote_zip_inspectable: true,
                ..DirectDetails::default()
            }),
            checksum: None,
        }
    }

    #[test]
    fn peeks_standard_stored_and_deflated_zip_reading_only_tail_and_cd() {
        let big_payload: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let archive = build_zip(|zip| {
            zip.add_directory("Docs/", SimpleFileOptions::default())
                .unwrap();
            zip.start_file(
                "Docs/readme.txt",
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
            )
            .unwrap();
            zip.write_all(b"hello remote zip!").unwrap();
            zip.start_file(
                "Data/blob.bin",
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
            )
            .unwrap();
            zip.write_all(&big_payload).unwrap();
        });
        let total = archive.len() as u64;
        let (server, served) = make_range_server(archive);
        let mut video = base_video(server.url("/bundle.zip"), total);

        let outcome = inspect_video(&mut video, None, &CancelToken::new()).unwrap();
        assert!(matches!(outcome, RemoteZipInspectOutcome::Inspected { .. }));
        assert_eq!(video.shared_files.len(), 2);
        assert_eq!(video.shared_files[0].path, "Docs/readme.txt");
        assert_eq!(video.shared_files[0].size, 17);
        assert_eq!(video.shared_files[1].path, "Data/blob.bin");
        assert_eq!(video.shared_files[1].size, 300_000);
        assert_eq!(video.direct.as_ref().unwrap().archive_size, Some(total));
        assert!(video.direct.as_ref().unwrap().remote_zip_inspected);
        assert!(
            served.load(Ordering::SeqCst) < total / 2,
            "peeking must fetch far less than the whole archive"
        );
    }

    #[test]
    fn peeks_zip64_archive_and_extracts_selected_entry() {
        let payload = b"zip64 contents preserved verbatim!".repeat(100);
        let archive = build_zip(|zip| {
            let options = SimpleFileOptions::default()
                .large_file(true)
                .compression_method(CompressionMethod::Deflated);
            zip.start_file("sub/item.txt", options).unwrap();
            zip.write_all(&payload).unwrap();
        });
        let total = archive.len() as u64;
        let (server, _) = make_range_server(archive.clone());
        let client = look::client().unwrap();
        let headers = HeaderMap::new();
        let index = fetch_index_with_headers(
            &client,
            &server.url("/big.zip"),
            &headers,
            Some(total),
            &CancelToken::new(),
        )
        .unwrap();
        assert_eq!(index.entries.len(), 1);
        let entry = &index.entries[0];
        assert_eq!(entry.path, "sub/item.txt");

        let folder = tempfile::tempdir().unwrap();
        let part_path = folder.path().join("entry.part");
        let out_path = folder.path().join("out.part");
        let slice = &archive[entry.header_start as usize..entry.next_offset as usize];
        std::fs::write(&part_path, slice).unwrap();
        extract_entry_from_part(
            &index,
            entry,
            &part_path,
            slice.len() as u64,
            &out_path,
            &CancelToken::new(),
        )
        .unwrap();
        assert_eq!(std::fs::read(&out_path).unwrap(), payload);
    }

    #[test]
    fn falls_back_on_non_range_server_encrypted_unsafe_empty_and_oversized_cd() {
        // 1. Server ignores Range (returns 200 OK).
        let plain_zip = build_zip(|zip| {
            zip.start_file("a.txt", SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"hi").unwrap();
        });
        let len = plain_zip.len() as u64;
        let server_200 = TestServer::start(move |_| {
            Reply::new(200, plain_zip.clone()).with("Content-Type", "application/zip")
        });
        let mut v = base_video(server_200.url("/no-range.zip"), len);
        assert_eq!(
            inspect_video(&mut v, None, &CancelToken::new()).unwrap(),
            RemoteZipInspectOutcome::Fallback {
                reason: RemoteZipFallback::RangeNotSupported
            }
        );
        assert!(!v.direct.as_ref().unwrap().remote_zip_inspectable);

        // 2. Encrypted entry.
        let encrypted = build_zip(|zip| {
            zip.start_file(
                "secret.txt",
                SimpleFileOptions::default().with_aes_encryption(zip::AesMode::Aes256, "pw"),
            )
            .unwrap();
            zip.write_all(b"top secret").unwrap();
        });
        let enc_len = encrypted.len() as u64;
        let (enc_server, _) = make_range_server(encrypted);
        let mut v_enc = base_video(enc_server.url("/secret.zip"), enc_len);
        assert_eq!(
            inspect_video(&mut v_enc, None, &CancelToken::new()).unwrap(),
            RemoteZipInspectOutcome::Fallback {
                reason: RemoteZipFallback::Encrypted
            }
        );

        // 3. Unsafe traversal path (`../evil.txt`).
        let unsafe_zip = build_zip(|zip| {
            zip.start_file("../evil.txt", SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"nope").unwrap();
        });
        let unsafe_len = unsafe_zip.len() as u64;
        let (unsafe_server, _) = make_range_server(unsafe_zip);
        let mut v_unsafe = base_video(unsafe_server.url("/bad.zip"), unsafe_len);
        assert_eq!(
            inspect_video(&mut v_unsafe, None, &CancelToken::new()).unwrap(),
            RemoteZipInspectOutcome::Fallback {
                reason: RemoteZipFallback::UnsafePath
            }
        );

        // 4. Empty (directory-only) archive.
        let empty_zip = build_zip(|zip| {
            zip.add_directory("only-dir/", SimpleFileOptions::default())
                .unwrap();
        });
        let empty_len = empty_zip.len() as u64;
        let (empty_server, _) = make_range_server(empty_zip);
        let mut v_empty = base_video(empty_server.url("/empty.zip"), empty_len);
        assert_eq!(
            inspect_video(&mut v_empty, None, &CancelToken::new()).unwrap(),
            RemoteZipInspectOutcome::Fallback {
                reason: RemoteZipFallback::Empty
            }
        );

        // 5. Synthetic EOCD advertising a 5 MiB Central Directory (> 4 MiB cap).
        let mut fake = vec![0u8; 22];
        fake[0..4].copy_from_slice(&EOCD_SIG.to_le_bytes());
        let big_cd: u32 = 5 * 1024 * 1024;
        fake[12..16].copy_from_slice(&big_cd.to_le_bytes());
        fake[16..20].copy_from_slice(&0u32.to_le_bytes());
        let fake_len = fake.len() as u64;
        let (fake_server, _) = make_range_server(fake);
        let mut v_huge = base_video(fake_server.url("/huge.zip"), fake_len);
        assert_eq!(
            inspect_video(&mut v_huge, None, &CancelToken::new()).unwrap(),
            RemoteZipInspectOutcome::Fallback {
                reason: RemoteZipFallback::CentralDirectoryTooLarge
            }
        );
    }

    #[test]
    fn parses_accept_ranges_and_zip_candidates() {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT_RANGES, HeaderValue::from_static("none, Bytes"));
        assert!(accept_ranges_bytes(&headers));
        headers.insert(ACCEPT_RANGES, HeaderValue::from_static("none"));
        assert!(!accept_ranges_bytes(&headers));
        assert!(is_zip_candidate("pack.ZIP", "application/octet-stream"));
        assert!(is_zip_candidate("download", "application/zip"));
        assert!(is_archive_candidate("pack.7z", "application/octet-stream"));
        assert!(is_archive_candidate(
            "download",
            "application/x-7z-compressed"
        ));
        assert!(is_archive_candidate("pack.rar", "application/octet-stream"));
        assert!(is_archive_candidate("download", "application/vnd.rar"));
        assert!(!is_archive_candidate(
            "pack.part1.rar",
            "application/vnd.rar"
        ));
        assert!(!is_archive_candidate(
            "pack.r00",
            "application/octet-stream"
        ));
        assert!(!is_archive_candidate(
            "pack.7z.001",
            "application/octet-stream"
        ));
        assert!(!is_zip_candidate("image.png", "image/png"));
    }
}
