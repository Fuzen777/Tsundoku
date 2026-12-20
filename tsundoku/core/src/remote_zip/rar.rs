//! Best-effort Range-backed header walking and sparse selective extraction for remote single-volume RAR4/RAR5
//! archives (`TSUN-163`).
//!
//! Multi-part volumes (`.part1.rar`, `.r00`, or volume/split flags), encrypted headers/entries, and archives whose
//! header walk exceeds `RAR_MAX_RANGE_HOPS` or `RAR_PEEK_TIMEOUT` fall back cleanly to normal full download. Solid
//! single-volume archives peek in read-only mode (`selectable = false`) and download in full.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use reqwest::blocking::Client;
use reqwest::header::HeaderMap;

use super::{
    PeekError, RemoteZipFallback, crc32_ieee, fetch_range_with_timeout, insert_chunk,
    missing_subranges, normalize_archive_path, read_from_chunks, read_u16_le, read_u32_le,
};
use crate::cancel::CancelToken;
use crate::downloads::DownloadError;

/// RAR4 signature (7 bytes).
const RAR4_SIG: &[u8; 7] = b"Rar!\x1A\x07\x00";
/// RAR5 signature (8 bytes).
const RAR5_SIG: &[u8; 8] = b"Rar!\x1A\x07\x01\x00";
/// Maximum HTTP `Range` requests spent walking one remote RAR archive's headers.
pub(crate) const RAR_MAX_RANGE_HOPS: usize = 64;
/// Total wall-clock timeout across all Range hops when peeking a remote RAR archive.
pub(crate) const RAR_PEEK_TIMEOUT: Duration = Duration::from_secs(10);
/// Default header read window to coalesce nearby headers into fewer Range requests.
const RAR_HEADER_WINDOW: u64 = 4096;
/// Sanity cap on any single RAR header block size.
const RAR_MAX_SINGLE_HEADER: u64 = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RarVersion {
    Rar4,
    Rar5,
}

/// One downloadable file entry parsed from a remote RAR4/RAR5 archive header walk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RemoteRarEntry {
    pub index: usize,
    pub path: String,
    pub uncompressed_size: u64,
    pub data_offset: u64,
    pub data_len: u64,
    /// Exact original header bytes, replayed into a minimal single-entry mini-RAR for `unrar_sys` extraction.
    pub raw_header: Vec<u8>,
}

/// Parsed single-volume RAR archive index.
#[derive(Debug, Clone)]
pub(crate) struct RemoteRarIndex {
    pub version: RarVersion,
    pub archive_size: u64,
    pub selectable: bool,
    pub entries: Vec<RemoteRarEntry>,
}

/// Walks a remote single-volume RAR4 or RAR5 archive's headers using bounded HTTP `Range` requests.
pub(crate) fn fetch_index_with_headers(
    client: &Client,
    url: &str,
    headers: &HeaderMap,
    expected_total: Option<u64>,
    cancel: &CancelToken,
) -> Result<RemoteRarIndex, PeekError> {
    fetch_index_with_limits(
        client,
        url,
        headers,
        expected_total,
        cancel,
        RAR_MAX_RANGE_HOPS,
        RAR_PEEK_TIMEOUT,
    )
}

/// Same as [`fetch_index_with_headers`], accepting explicit hop and timeout caps (used by unit tests).
pub(crate) fn fetch_index_with_limits(
    client: &Client,
    url: &str,
    headers: &HeaderMap,
    expected_total: Option<u64>,
    cancel: &CancelToken,
    max_hops: usize,
    timeout: Duration,
) -> Result<RemoteRarIndex, PeekError> {
    let total = expected_total
        .filter(|&size| size >= 16)
        .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;

    let mut cursor = RangeCursor {
        client,
        url,
        headers,
        archive_size: total,
        chunks: Vec::new(),
        hops: 0,
        max_hops,
        deadline: Instant::now() + timeout,
        cancel,
    };

    let mut sig = [0u8; 8];
    cursor.read_exact(0, &mut sig)?;
    if &sig == RAR5_SIG {
        parse_rar5(&mut cursor)
    } else if &sig[..7] == RAR4_SIG {
        parse_rar4(&mut cursor)
    } else {
        Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive))
    }
}

/// Assembles a minimal contiguous single-entry RAR around one downloaded payload `.part` file, extracts it via
/// `unrar_sys`, and cleans up the temporary mini-RAR file.
pub(crate) fn extract_entry_from_part(
    version: RarVersion,
    entry: &RemoteRarEntry,
    part_path: &Path,
    temp_folder: &Path,
    dest_part: &Path,
    cancel: &CancelToken,
) -> Result<Option<SystemTime>, DownloadError> {
    let mini_path = temp_folder.join(format!("rar-mini-{}.rar", entry.index));
    let result = (|| {
        let mut mini = File::create(&mini_path).map_err(|error| DownloadError::Folder {
            path: mini_path.display().to_string(),
            detail: error.to_string(),
        })?;
        match version {
            RarVersion::Rar5 => {
                mini.write_all(RAR5_SIG)
                    .map_err(|error| write_err(&mini_path, &error))?;
                // Minimal RAR5 Main Archive Header (type=1, flags=0, archive_flags=0), omitting any QOpen locator.
                write_rar5_block(&mut mini, &[1, 0, 0])
                    .map_err(|error| write_err(&mini_path, &error))?;
            }
            RarVersion::Rar4 => {
                mini.write_all(RAR4_SIG)
                    .map_err(|error| write_err(&mini_path, &error))?;
                // Minimal RAR4 Main Archive Header (type=0x73, flags=0, size=13).
                let mut body = [0u8; 11];
                body[0] = 0x73;
                body[3..5].copy_from_slice(&13u16.to_le_bytes());
                let crc = (crc32_ieee(&body) & 0xFFFF) as u16;
                mini.write_all(&crc.to_le_bytes())
                    .and_then(|()| mini.write_all(&body))
                    .map_err(|error| write_err(&mini_path, &error))?;
            }
        }
        mini.write_all(&entry.raw_header)
            .map_err(|error| write_err(&mini_path, &error))?;
        if entry.data_len > 0 {
            let mut part = File::open(part_path).map_err(|error| DownloadError::Folder {
                path: part_path.display().to_string(),
                detail: error.to_string(),
            })?;
            io::copy(&mut part, &mut mini).map_err(|error| write_err(&mini_path, &error))?;
        }
        match version {
            RarVersion::Rar5 => {
                // Minimal RAR5 End-of-Archive Header (type=5, flags=0, end_flags=0), omitting EARC_DATACRC.
                write_rar5_block(&mut mini, &[5, 0, 0])
                    .map_err(|error| write_err(&mini_path, &error))?;
            }
            RarVersion::Rar4 => {
                // Minimal RAR4 End-of-Archive Header (type=0x7B, flags=0x4000, size=7).
                let body: [u8; 5] = [0x7B, 0x00, 0x40, 0x07, 0x00];
                let crc = (crc32_ieee(&body) & 0xFFFF) as u16;
                mini.write_all(&crc.to_le_bytes())
                    .and_then(|()| mini.write_all(&body))
                    .map_err(|error| write_err(&mini_path, &error))?;
            }
        }
        mini.flush()
            .map_err(|error| write_err(&mini_path, &error))?;
        drop(mini);

        crate::unpack::rar::extract_single_entry_to_part(&mini_path, dest_part, &entry.path, cancel)
    })();
    let _ = fs::remove_file(&mini_path);
    result
}

fn write_err(path: &Path, error: &io::Error) -> DownloadError {
    DownloadError::Folder {
        path: path.display().to_string(),
        detail: error.to_string(),
    }
}

fn write_rar5_block(writer: &mut impl Write, body: &[u8]) -> io::Result<()> {
    let size = encode_vint(body.len() as u64);
    let mut crc_input = Vec::with_capacity(size.len() + body.len());
    crc_input.extend_from_slice(&size);
    crc_input.extend_from_slice(body);
    let crc = crc32_ieee(&crc_input);
    writer.write_all(&crc.to_le_bytes())?;
    writer.write_all(&crc_input)
}

fn encode_vint(mut value: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(10);
    loop {
        let mut byte = (value & 0x7F) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
    out
}

struct RangeCursor<'a> {
    client: &'a Client,
    url: &'a str,
    headers: &'a HeaderMap,
    archive_size: u64,
    chunks: Vec<(u64, Vec<u8>)>,
    hops: usize,
    max_hops: usize,
    deadline: Instant,
    cancel: &'a CancelToken,
}

impl RangeCursor<'_> {
    fn ensure(&mut self, offset: u64, len: u64) -> Result<(), PeekError> {
        let end_exclusive = offset
            .checked_add(len)
            .filter(|&end| end <= self.archive_size)
            .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
        let missing = missing_subranges(offset, end_exclusive, &self.chunks);
        for (miss_start, miss_end) in missing {
            if self.cancel.is_cancelled() {
                return Err(PeekError::Cancelled);
            }
            let remaining = self
                .deadline
                .checked_duration_since(Instant::now())
                .filter(|duration| !duration.is_zero())
                .ok_or(PeekError::Fallback(RemoteZipFallback::Network))?;
            if self.hops >= self.max_hops {
                return Err(PeekError::Fallback(
                    RemoteZipFallback::CentralDirectoryTooLarge,
                ));
            }
            // Coalesce small sequential reads into a window without jumping across already-cached chunks.
            let next_cached_start = self
                .chunks
                .iter()
                .filter_map(|(start, _)| (*start >= miss_end).then_some(*start))
                .min()
                .unwrap_or(self.archive_size);
            let window_end = miss_start
                .saturating_add(RAR_HEADER_WINDOW)
                .max(miss_end)
                .min(next_cached_start)
                .min(self.archive_size);
            let (slice, confirmed_total) = fetch_range_with_timeout(
                self.client,
                self.url,
                self.headers,
                miss_start,
                window_end - 1,
                Some(self.archive_size),
                self.cancel,
                Some(remaining),
            )?;
            self.archive_size = confirmed_total;
            self.hops += 1;
            insert_chunk(&mut self.chunks, miss_start, slice);
        }
        Ok(())
    }

    fn read_exact(&mut self, offset: u64, out: &mut [u8]) -> Result<(), PeekError> {
        self.ensure(offset, out.len() as u64)?;
        read_from_chunks(&self.chunks, offset, out)
    }

    fn read_vec(&mut self, offset: u64, len: u64) -> Result<Vec<u8>, PeekError> {
        let len_usize = usize::try_from(len)
            .map_err(|_| PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
        let mut out = vec![0u8; len_usize];
        self.read_exact(offset, &mut out)?;
        Ok(out)
    }
}

fn read_vint(bytes: &[u8], cursor: &mut usize) -> Result<u64, PeekError> {
    let mut value = 0u64;
    let mut shift = 0u32;
    for _ in 0..10 {
        let &byte = bytes
            .get(*cursor)
            .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
        *cursor += 1;
        value |= u64::from(byte & 0x7F)
            .checked_shl(shift)
            .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
        if (byte & 0x80) == 0 {
            return Ok(value);
        }
        shift += 7;
    }
    Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive))
}

fn parse_rar5(cursor: &mut RangeCursor<'_>) -> Result<RemoteRarIndex, PeekError> {
    let mut offset = RAR5_SIG.len() as u64;
    let mut is_solid = false;
    let mut entries = Vec::new();
    let mut seen_paths = HashSet::new();

    while offset < cursor.archive_size {
        let remaining_bytes = cursor.archive_size - offset;
        if remaining_bytes < 7 {
            return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
        }
        let prefix_len = remaining_bytes.min(16);
        let prefix = cursor.read_vec(offset, prefix_len)?;
        let expected_crc = read_u32_le(&prefix, 0);
        let mut pos = 4usize;
        let head_size = read_vint(&prefix, &mut pos)?;
        if head_size == 0 || head_size > RAR_MAX_SINGLE_HEADER {
            return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
        }
        let total_header_len = (pos as u64)
            .checked_add(head_size)
            .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
        let header_end = offset
            .checked_add(total_header_len)
            .filter(|&end| end <= cursor.archive_size)
            .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;

        let raw_header = cursor.read_vec(offset, total_header_len)?;
        if crc32_ieee(&raw_header[4..]) != expected_crc {
            return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
        }

        let body = &raw_header[pos..];
        let mut bpos = 0usize;
        let head_type = read_vint(body, &mut bpos)?;
        let head_flags = read_vint(body, &mut bpos)?;
        let extra_size = if head_flags & 0x0001 != 0 {
            read_vint(body, &mut bpos)?
        } else {
            0
        };
        let data_size = if head_flags & 0x0002 != 0 {
            read_vint(body, &mut bpos)?
        } else {
            0
        };
        // HFL_SPLITBEFORE (0x08) | HFL_SPLITAFTER (0x10)
        if head_flags & 0x0018 != 0 {
            return Err(PeekError::Fallback(RemoteZipFallback::MultiPart));
        }
        let next_offset = header_end
            .checked_add(data_size)
            .filter(|&end| end <= cursor.archive_size)
            .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;

        let extra_len = usize::try_from(extra_size)
            .ok()
            .filter(|&len| len <= body.len().saturating_sub(bpos))
            .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
        let extra_start = body.len() - extra_len;
        let extra = &body[extra_start..];
        let main_body = &body[..extra_start];

        match head_type {
            // Archive encryption header.
            4 => return Err(PeekError::Fallback(RemoteZipFallback::Encrypted)),
            // End of archive.
            5 => break,
            // Main archive header.
            1 => {
                let archive_flags = read_vint(main_body, &mut bpos)?;
                if archive_flags & 0x0001 != 0 {
                    return Err(PeekError::Fallback(RemoteZipFallback::MultiPart));
                }
                if archive_flags & 0x0004 != 0 {
                    is_solid = true;
                }
            }
            // File header.
            2 => {
                let file_flags = read_vint(main_body, &mut bpos)?;
                let unpacked_size = read_vint(main_body, &mut bpos)?;
                let _attributes = read_vint(main_body, &mut bpos)?;
                if file_flags & 0x0008 != 0 {
                    // FHFL_UNPUNKNOWN
                    return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
                }
                if file_flags & 0x0002 != 0 {
                    // FHFL_UTIME
                    bpos = bpos
                        .checked_add(4)
                        .filter(|&p| p <= main_body.len())
                        .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
                }
                if file_flags & 0x0004 != 0 {
                    // FHFL_CRC32
                    bpos = bpos
                        .checked_add(4)
                        .filter(|&p| p <= main_body.len())
                        .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
                }
                let compression_info = read_vint(main_body, &mut bpos)?;
                if compression_info & 0x0040 != 0 {
                    is_solid = true;
                }
                let _host_os = read_vint(main_body, &mut bpos)?;
                let name_len = usize::try_from(read_vint(main_body, &mut bpos)?)
                    .ok()
                    .filter(|&len| bpos.checked_add(len).is_some_and(|e| e <= main_body.len()))
                    .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
                let raw_name = std::str::from_utf8(&main_body[bpos..bpos + name_len])
                    .map_err(|_| PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;

                let mut is_symlink = false;
                let mut epos = 0usize;
                while epos < extra.len() {
                    let rec_size = usize::try_from(read_vint(extra, &mut epos)?)
                        .ok()
                        .filter(|&len| epos.checked_add(len).is_some_and(|e| e <= extra.len()))
                        .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
                    let rec_end = epos + rec_size;
                    let mut rpos = epos;
                    let rec_type = read_vint(&extra[..rec_end], &mut rpos)?;
                    match rec_type {
                        // FHEXTRA_CRYPT
                        0x01 => return Err(PeekError::Fallback(RemoteZipFallback::Encrypted)),
                        // FHEXTRA_REDIR
                        0x05 => is_symlink = true,
                        _ => {}
                    }
                    epos = rec_end;
                }

                let path = normalize_archive_path(raw_name)?;
                let is_dir = (file_flags & 0x0001) != 0;
                if !is_dir && !is_symlink {
                    if !seen_paths.insert(path.clone()) {
                        return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
                    }
                    let index = entries.len();
                    entries.push(RemoteRarEntry {
                        index,
                        path,
                        uncompressed_size: unpacked_size,
                        data_offset: header_end,
                        data_len: data_size,
                        raw_header,
                    });
                }
            }
            // Service block or unknown non-fatal block.
            _ => {}
        }
        offset = next_offset;
    }

    if entries.is_empty() {
        return Err(PeekError::Fallback(RemoteZipFallback::Empty));
    }
    Ok(RemoteRarIndex {
        version: RarVersion::Rar5,
        archive_size: cursor.archive_size,
        selectable: !is_solid,
        entries,
    })
}

fn parse_rar4(cursor: &mut RangeCursor<'_>) -> Result<RemoteRarIndex, PeekError> {
    let mut offset = RAR4_SIG.len() as u64;
    let mut is_solid = false;
    let mut entries = Vec::new();
    let mut seen_paths = HashSet::new();

    while offset + 7 <= cursor.archive_size {
        let mut head = [0u8; 7];
        cursor.read_exact(offset, &mut head)?;
        let head_crc = read_u16_le(&head, 0);
        let head_type = head[2];
        let head_flags = read_u16_le(&head, 3);
        let head_size = read_u16_le(&head, 5);
        if head_size < 7 {
            return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
        }
        let raw_header = cursor.read_vec(offset, u64::from(head_size))?;
        let computed_crc = (crc32_ieee(&raw_header[2..]) & 0xFFFF) as u16;
        if computed_crc != head_crc && !(head_type == 0x7B && head_crc == 0) {
            return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
        }

        match head_type {
            // End of archive.
            0x7B => break,
            // Main archive header.
            0x73 => {
                if head_flags & 0x0001 != 0 {
                    return Err(PeekError::Fallback(RemoteZipFallback::MultiPart));
                }
                if head_flags & 0x0080 != 0 {
                    return Err(PeekError::Fallback(RemoteZipFallback::Encrypted));
                }
                if head_flags & 0x0008 != 0 {
                    is_solid = true;
                }
                let add_size = if head_flags & 0x8000 != 0 && raw_header.len() >= 11 {
                    u64::from(read_u32_le(&raw_header, 7))
                } else {
                    0
                };
                offset = offset
                    .checked_add(u64::from(head_size))
                    .and_then(|pos| pos.checked_add(add_size))
                    .filter(|&pos| pos <= cursor.archive_size)
                    .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
            }
            // File header.
            0x74 => {
                if raw_header.len() < 32 {
                    return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
                }
                if head_flags & 0x0003 != 0 {
                    // LHD_SPLIT_BEFORE | LHD_SPLIT_AFTER
                    return Err(PeekError::Fallback(RemoteZipFallback::MultiPart));
                }
                if head_flags & 0x0004 != 0 {
                    return Err(PeekError::Fallback(RemoteZipFallback::Encrypted));
                }
                if head_flags & 0x0010 != 0 {
                    is_solid = true;
                }
                let pack_low = read_u32_le(&raw_header, 7);
                let unp_low = read_u32_le(&raw_header, 11);
                let host_os = raw_header[15];
                let name_size = usize::from(read_u16_le(&raw_header, 26));
                let attr = read_u32_le(&raw_header, 28);
                let (high_pack, high_unp, name_off) = if head_flags & 0x0100 != 0 {
                    if raw_header.len() < 40 {
                        return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
                    }
                    (
                        read_u32_le(&raw_header, 32),
                        read_u32_le(&raw_header, 36),
                        40usize,
                    )
                } else {
                    (0u32, 0u32, 32usize)
                };
                if name_off + name_size > raw_header.len() {
                    return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
                }
                let pack_size = (u64::from(high_pack) << 32) | u64::from(pack_low);
                let unp_size = (u64::from(high_unp) << 32) | u64::from(unp_low);
                let raw_name = decode_rar4_name(
                    &raw_header[name_off..name_off + name_size],
                    head_flags & 0x0200 != 0,
                );
                let path = normalize_archive_path(&raw_name)?;
                let is_dir = (head_flags & 0x00E0) == 0x00E0;
                let is_symlink = (host_os == 3 && (attr & 0xF000) == 0xA000)
                    || (host_os == 2 && (attr & 0x0400) != 0);
                let data_offset = offset
                    .checked_add(u64::from(head_size))
                    .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
                let next_offset = data_offset
                    .checked_add(pack_size)
                    .filter(|&end| end <= cursor.archive_size)
                    .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;

                if !is_dir && !is_symlink {
                    if !seen_paths.insert(path.clone()) {
                        return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
                    }
                    let index = entries.len();
                    entries.push(RemoteRarEntry {
                        index,
                        path,
                        uncompressed_size: unp_size,
                        data_offset,
                        data_len: pack_size,
                        raw_header,
                    });
                }
                offset = next_offset;
            }
            _ => {
                let add_size = if head_flags & 0x8000 != 0 && raw_header.len() >= 11 {
                    u64::from(read_u32_le(&raw_header, 7))
                } else {
                    0
                };
                offset = offset
                    .checked_add(u64::from(head_size))
                    .and_then(|pos| pos.checked_add(add_size))
                    .filter(|&pos| pos <= cursor.archive_size)
                    .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
            }
        }
    }

    if entries.is_empty() {
        return Err(PeekError::Fallback(RemoteZipFallback::Empty));
    }
    Ok(RemoteRarIndex {
        version: RarVersion::Rar4,
        archive_size: cursor.archive_size,
        selectable: !is_solid,
        entries,
    })
}

/// Decodes a RAR4 filename using UnRAR's compact UTF-16 encoding when `unicode_flag` (`LHD_UNICODE`) is set.
fn decode_rar4_name(raw: &[u8], unicode_flag: bool) -> String {
    if !unicode_flag {
        return String::from_utf8_lossy(raw).into_owned();
    }
    let Some(sep) = raw.iter().position(|&b| b == 0) else {
        return String::from_utf8_lossy(raw).into_owned();
    };
    let std_name = &raw[..sep];
    let enc = &raw[sep + 1..];
    if enc.is_empty() {
        return String::from_utf8_lossy(std_name).into_owned();
    }
    let high_byte = enc[0];
    let mut enc_pos = 1usize;
    let mut flag_bits = 0u8;
    let mut flags = 0u8;
    let mut std_pos = 0usize;
    let mut units: Vec<u16> = Vec::with_capacity(std_name.len());

    while enc_pos < enc.len() {
        if flag_bits == 0 {
            flags = enc[enc_pos];
            enc_pos += 1;
            flag_bits = 8;
        }
        let op = flags >> 6;
        flags <<= 2;
        flag_bits -= 2;
        match op {
            0 => {
                if enc_pos >= enc.len() {
                    break;
                }
                units.push(u16::from(enc[enc_pos]));
                enc_pos += 1;
                std_pos += 1;
            }
            1 => {
                if enc_pos >= enc.len() {
                    break;
                }
                units.push((u16::from(high_byte) << 8) | u16::from(enc[enc_pos]));
                enc_pos += 1;
                std_pos += 1;
            }
            2 => {
                if enc_pos + 1 >= enc.len() {
                    break;
                }
                units.push((u16::from(enc[enc_pos + 1]) << 8) | u16::from(enc[enc_pos]));
                enc_pos += 2;
                std_pos += 1;
            }
            _ => {
                if enc_pos >= enc.len() {
                    break;
                }
                let length = enc[enc_pos];
                enc_pos += 1;
                if length & 0x80 != 0 {
                    if enc_pos >= enc.len() {
                        break;
                    }
                    let correction = enc[enc_pos];
                    enc_pos += 1;
                    let count = usize::from((length & 0x7F) + 2);
                    for _ in 0..count {
                        if std_pos >= std_name.len() {
                            break;
                        }
                        let low = std_name[std_pos].wrapping_add(correction);
                        units.push((u16::from(high_byte) << 8) | u16::from(low));
                        std_pos += 1;
                    }
                } else {
                    let count = usize::from(length + 2);
                    for _ in 0..count {
                        if std_pos >= std_name.len() {
                            break;
                        }
                        units.push(u16::from(std_name[std_pos]));
                        std_pos += 1;
                    }
                }
            }
        }
    }
    if units.is_empty() {
        String::from_utf8_lossy(std_name).into_owned()
    } else {
        String::from_utf16_lossy(&units)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    use super::*;
    use crate::browser::look;
    use crate::hosts::test_server::{Reply, TestServer};
    use crate::metadata::{DirectDetails, FileContents, VideoInfo};
    use crate::remote_zip::{RemoteZipInspectOutcome, inspect_video, tests::make_range_server};

    fn fixture(name: &str) -> Vec<u8> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/archives")
            .join(name);
        std::fs::read(path).expect("fixture exists")
    }

    fn base_rar_video(url: String, title: &str, size: u64) -> VideoInfo {
        VideoInfo {
            site: "127.0.0.1".to_owned(),
            site_name: "127.0.0.1".to_owned(),
            video_id: "rar-1".to_owned(),
            url,
            title: title.to_owned(),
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

    /// Builds a valid Store-compressed RAR5 archive in pure Rust (verified directly through `unrar_sys`).
    pub(crate) fn build_rar5_store(entries: &[(&str, &[u8])], solid: bool) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(RAR5_SIG);
        let main_flags: u8 = if solid { 0x04 } else { 0x00 };
        write_rar5_block(&mut out, &[1, 0, main_flags]).unwrap();

        for (name, data) in entries {
            let mut body = Vec::new();
            body.extend_from_slice(&encode_vint(2)); // type = file
            body.extend_from_slice(&encode_vint(0x0002)); // flags = HFL_DATA
            body.extend_from_slice(&encode_vint(data.len() as u64)); // data_size
            body.extend_from_slice(&encode_vint(0x0004)); // file_flags = FHFL_CRC32
            body.extend_from_slice(&encode_vint(data.len() as u64)); // unpacked_size
            body.extend_from_slice(&encode_vint(0x20)); // attributes (FILE_ATTRIBUTE_ARCHIVE)
            body.extend_from_slice(&crc32_ieee(data).to_le_bytes()); // data CRC32
            // comp_info: version 0, store method 0, solid bit 0x40 when solid
            let comp_info: u64 = if solid { 0x40 } else { 0 };
            body.extend_from_slice(&encode_vint(comp_info));
            body.extend_from_slice(&encode_vint(0)); // host_os = Windows
            body.extend_from_slice(&encode_vint(name.len() as u64));
            body.extend_from_slice(name.as_bytes());
            write_rar5_block(&mut out, &body).unwrap();
            out.extend_from_slice(data);
        }
        write_rar5_block(&mut out, &[5, 0, 0]).unwrap();
        out
    }

    /// Builds a valid Store-compressed RAR4 archive in pure Rust (verified directly through `unrar_sys`).
    pub(crate) fn build_rar4_store(entries: &[(&str, &[u8])], solid: bool) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(RAR4_SIG);
        let mut main = [0u8; 11];
        main[0] = 0x73;
        let main_flags: u16 = if solid { 0x0008 } else { 0x0000 };
        main[1..3].copy_from_slice(&main_flags.to_le_bytes());
        main[3..5].copy_from_slice(&13u16.to_le_bytes());
        let main_crc = (crc32_ieee(&main) & 0xFFFF) as u16;
        out.extend_from_slice(&main_crc.to_le_bytes());
        out.extend_from_slice(&main);

        for (name, data) in entries {
            let name_bytes = name.as_bytes();
            let head_size = 32 + name_bytes.len();
            let mut body = Vec::with_capacity(head_size - 2);
            body.push(0x74); // file header
            let flags: u16 = 0x8000 | if solid { 0x0010 } else { 0x0000 };
            body.extend_from_slice(&flags.to_le_bytes());
            body.extend_from_slice(&(head_size as u16).to_le_bytes());
            body.extend_from_slice(&(data.len() as u32).to_le_bytes()); // pack_size
            body.extend_from_slice(&(data.len() as u32).to_le_bytes()); // unp_size
            body.push(0); // host_os = MS-DOS
            body.extend_from_slice(&crc32_ieee(data).to_le_bytes()); // file_crc
            body.extend_from_slice(&0u32.to_le_bytes()); // file_time
            body.push(29); // unp_ver
            body.push(0x30); // method = Store
            body.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            body.extend_from_slice(&0x20u32.to_le_bytes()); // file_attr
            body.extend_from_slice(name_bytes);
            let crc = (crc32_ieee(&body) & 0xFFFF) as u16;
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&body);
            out.extend_from_slice(data);
        }

        let end: [u8; 5] = [0x7B, 0x00, 0x40, 0x07, 0x00];
        let end_crc = (crc32_ieee(&end) & 0xFFFF) as u16;
        out.extend_from_slice(&end_crc.to_le_bytes());
        out.extend_from_slice(&end);
        out
    }

    #[test]
    fn peeks_and_selectively_extracts_rar5_and_rar4_non_solid() {
        let big = vec![0xABu8; 250_000];
        for (label, archive, ext) in [
            (
                "rar5",
                build_rar5_store(
                    &[
                        ("docs/readme.txt", b"hello remote rar5!"),
                        ("huge/blob.bin", &big),
                        ("sub/note.txt", b"second file"),
                    ],
                    false,
                ),
                "rar",
            ),
            (
                "rar4",
                build_rar4_store(
                    &[
                        ("docs/readme.txt", b"hello remote rar4!"),
                        ("huge/blob.bin", &big),
                        ("sub/note.txt", b"second file"),
                    ],
                    false,
                ),
                "rar",
            ),
        ] {
            let total = archive.len() as u64;
            let (server, served) = make_range_server(archive.clone());
            let mut video = base_rar_video(
                server.url(&format!("/{label}.{ext}")),
                &format!("{label}.{ext}"),
                total,
            );
            let outcome = inspect_video(&mut video, None, &CancelToken::new()).unwrap();
            assert!(
                matches!(outcome, RemoteZipInspectOutcome::Inspected { .. }),
                "{label}"
            );
            assert_eq!(video.shared_files.len(), 3, "{label}");
            assert_eq!(
                video.direct.as_ref().unwrap().remote_archive_selectable,
                Some(true),
                "{label}"
            );
            assert!(
                served.load(Ordering::SeqCst) < total / 4,
                "{label} peek must skip huge payload"
            );

            let client = look::client().unwrap();
            let index = fetch_index_with_headers(
                &client,
                &server.url(&format!("/{label}.{ext}")),
                &HeaderMap::new(),
                Some(total),
                &CancelToken::new(),
            )
            .unwrap();
            let target = index
                .entries
                .iter()
                .find(|entry| entry.path == "docs/readme.txt")
                .unwrap();
            let dir = tempfile::tempdir().unwrap();
            let part = dir.path().join("entry.part");
            let out = dir.path().join("out.part");
            std::fs::write(
                &part,
                &archive
                    [target.data_offset as usize..(target.data_offset + target.data_len) as usize],
            )
            .unwrap();
            extract_entry_from_part(
                index.version,
                target,
                &part,
                dir.path(),
                &out,
                &CancelToken::new(),
            )
            .unwrap();
            let expected = if label == "rar5" {
                &b"hello remote rar5!"[..]
            } else {
                &b"hello remote rar4!"[..]
            };
            assert_eq!(std::fs::read(&out).unwrap(), expected, "{label}");
        }
    }

    #[test]
    fn peeks_solid_rar5_and_rar4_as_read_only() {
        for (label, archive) in [
            (
                "rar5-solid",
                build_rar5_store(&[("a.txt", b"one"), ("b.txt", b"two")], true),
            ),
            (
                "rar4-solid",
                build_rar4_store(&[("a.txt", b"one"), ("b.txt", b"two")], true),
            ),
        ] {
            let total = archive.len() as u64;
            let (server, _) = make_range_server(archive);
            let mut video = base_rar_video(
                server.url(&format!("/{label}.rar")),
                &format!("{label}.rar"),
                total,
            );
            let outcome = inspect_video(&mut video, None, &CancelToken::new()).unwrap();
            assert!(
                matches!(outcome, RemoteZipInspectOutcome::Inspected { .. }),
                "{label}"
            );
            assert_eq!(video.shared_files.len(), 2, "{label}");
            assert_eq!(
                video.direct.as_ref().unwrap().remote_archive_selectable,
                Some(false),
                "{label}"
            );
        }
    }

    #[test]
    fn falls_back_on_multipart_and_encrypted_real_rar_fixtures() {
        // Multi-part filename rejection without any HTTP call.
        let mut by_name = base_rar_video(
            "http://127.0.0.1:1/pack.part1.rar".to_owned(),
            "pack.part1.rar",
            10_000,
        );
        assert_eq!(
            inspect_video(&mut by_name, None, &CancelToken::new()).unwrap(),
            RemoteZipInspectOutcome::Fallback {
                reason: RemoteZipFallback::MultiPart
            }
        );
        assert!(!by_name.direct.as_ref().unwrap().remote_zip_inspectable);

        // Real multi-part RAR5 & RAR3 fixtures served under single-file `.rar` names.
        for name in ["rar5-vols.part1.rar", "rar3-old.rar", "missing.part1.rar"] {
            let bytes = fixture(name);
            let len = bytes.len() as u64;
            let (server, _) = make_range_server(bytes);
            let mut video = base_rar_video(server.url("/single.rar"), "single.rar", len);
            assert_eq!(
                inspect_video(&mut video, None, &CancelToken::new()).unwrap(),
                RemoteZipInspectOutcome::Fallback {
                    reason: RemoteZipFallback::MultiPart
                },
                "{name}"
            );
            assert!(
                !video.direct.as_ref().unwrap().remote_zip_inspectable,
                "{name}"
            );
        }

        // Real encrypted RAR5 & RAR3 fixtures (header-encrypted and content-encrypted).
        for name in ["rar5-hpsw.rar", "rar5-psw.rar", "rar3-comment-hpsw.rar"] {
            let bytes = fixture(name);
            let len = bytes.len() as u64;
            let (server, _) = make_range_server(bytes);
            let mut video = base_rar_video(server.url("/secret.rar"), "secret.rar", len);
            assert_eq!(
                inspect_video(&mut video, None, &CancelToken::new()).unwrap(),
                RemoteZipInspectOutcome::Fallback {
                    reason: RemoteZipFallback::Encrypted
                },
                "{name}"
            );
            assert!(
                !video.direct.as_ref().unwrap().remote_zip_inspectable,
                "{name}"
            );
        }
    }

    #[test]
    fn enforces_hop_cap_timeout_and_cross_origin_redirect_stripping_for_rar() {
        // 1. Hop cap exceeded (each entry padded beyond RAR_HEADER_WINDOW).
        let spacer = vec![0u8; (RAR_HEADER_WINDOW + 128) as usize];
        let entries: Vec<(String, &[u8])> = (0..10)
            .map(|i| (format!("f{i}.bin"), spacer.as_slice()))
            .collect();
        let entry_refs: Vec<(&str, &[u8])> =
            entries.iter().map(|(n, d)| (n.as_str(), *d)).collect();
        let many = build_rar5_store(&entry_refs, false);
        let many_len = many.len() as u64;
        let (many_srv, _) = make_range_server(many);
        let client = look::client().unwrap();
        let err = fetch_index_with_limits(
            &client,
            &many_srv.url("/many.rar"),
            &HeaderMap::new(),
            Some(many_len),
            &CancelToken::new(),
            3,
            Duration::from_secs(5),
        )
        .unwrap_err();
        assert_eq!(
            err,
            PeekError::Fallback(RemoteZipFallback::CentralDirectoryTooLarge)
        );

        // 2. Timeout exceeded.
        let slow = TestServer::start(move |_| {
            std::thread::sleep(Duration::from_millis(450));
            Reply::new(206, vec![0u8; 8])
                .with("Accept-Ranges", "bytes")
                .with("Content-Range", "bytes 0-7/1024")
        });
        let started = Instant::now();
        let timeout_err = fetch_index_with_limits(
            &client,
            &slow.url("/slow.rar"),
            &HeaderMap::new(),
            Some(1024),
            &CancelToken::new(),
            10,
            Duration::from_millis(150),
        )
        .unwrap_err();
        assert_eq!(timeout_err, PeekError::Fallback(RemoteZipFallback::Network));
        assert!(started.elapsed() < Duration::from_secs(2));

        // 3. Cross-origin redirect strips Cookie and Authorization.
        let rar_bytes = build_rar5_store(&[("ok.txt", b"redirected rar")], false);
        let rar_len = rar_bytes.len() as u64;
        let target_cookie = Arc::new(std::sync::Mutex::new(None::<String>));
        let target_auth = Arc::new(std::sync::Mutex::new(None::<String>));
        let tc = Arc::clone(&target_cookie);
        let ta = Arc::clone(&target_auth);
        let target = TestServer::start(move |request| {
            *tc.lock().unwrap() = request.header("cookie").map(str::to_owned);
            *ta.lock().unwrap() = request.header("authorization").map(str::to_owned);
            let span = request
                .header("range")
                .unwrap()
                .strip_prefix("bytes=")
                .unwrap();
            let (s, e) = span.split_once('-').unwrap();
            let start = s.parse::<usize>().unwrap();
            let end = e.parse::<usize>().unwrap().min(rar_bytes.len() - 1);
            Reply::new(206, rar_bytes[start..=end].to_vec())
                .with("Accept-Ranges", "bytes")
                .with(
                    "Content-Range",
                    format!("bytes {start}-{end}/{}", rar_bytes.len()),
                )
        });
        let target_url = target.url("/final.rar");
        let origin_cookie = Arc::new(std::sync::Mutex::new(None::<String>));
        let origin_auth = Arc::new(std::sync::Mutex::new(None::<String>));
        let oc = Arc::clone(&origin_cookie);
        let oa = Arc::clone(&origin_auth);
        let origin = TestServer::start(move |request| {
            *oc.lock().unwrap() = request.header("cookie").map(str::to_owned);
            *oa.lock().unwrap() = request.header("authorization").map(str::to_owned);
            Reply::new(302, Vec::<u8>::new()).with("Location", target_url.clone())
        });
        let mut headers = HeaderMap::new();
        headers.insert(reqwest::header::COOKIE, "sid=rar-secret".parse().unwrap());
        headers.insert(
            reqwest::header::AUTHORIZATION,
            "Bearer rar-token".parse().unwrap(),
        );
        let index = fetch_index_with_headers(
            &client,
            &origin.url("/start.rar"),
            &headers,
            Some(rar_len),
            &CancelToken::new(),
        )
        .unwrap();
        assert_eq!(index.entries.len(), 1);
        assert_eq!(
            origin_cookie.lock().unwrap().as_deref(),
            Some("sid=rar-secret")
        );
        assert_eq!(
            origin_auth.lock().unwrap().as_deref(),
            Some("Bearer rar-token")
        );
        assert!(target_cookie.lock().unwrap().is_none());
        assert!(target_auth.lock().unwrap().is_none());
    }
}
