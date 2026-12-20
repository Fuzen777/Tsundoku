//! Range-backed peeking and selective block extraction for remote HTTP(S) `.7z` archives (`TSUN-163`).
//!
//! Reads the 32-byte Start Header and tail Next Header (plus the encoded-header stream right before it) in 2 HTTP
//! `Range` requests for typical archives. Non-solid and multi-block solid archives support selective per-block
//! download; single-block solid archives return a read-only preview (`selectable = false`) and fall back to full
//! download.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use reqwest::blocking::Client;
use reqwest::header::HeaderMap;
use sevenz_rust2::{Archive, BlockDecoder, EncoderMethod, Error as SevenZError, Password};

use super::{
    MAX_CENTRAL_DIRECTORY_BYTES, PeekError, RemoteZipFallback, TAIL_PROBE_BYTES, crc32_ieee,
    fetch_range, insert_chunk, missing_subranges, normalize_archive_path, read_chunks_at,
    read_u32_le, read_u64_le, seek_virtual,
};
use crate::cancel::CancelToken;
use crate::downloads::DownloadError;
use crate::metadata::PreviewError;
use crate::unpack::files::from_file_time;

/// Standard 6-byte 7z signature.
const SEVENZ_SIG: &[u8; 6] = b"7z\xBC\xAF\x27\x1C";
/// Fixed 32-byte 7z Start Header length.
pub(crate) const SEVENZ_START_HEADER_LEN: u64 = 32;
/// Maximum total bytes fetched while inspecting a remote `.7z` header.
const MAX_7Z_HEADER_FETCH_BYTES: u64 = MAX_CENTRAL_DIRECTORY_BYTES;
/// Safety cap on on-demand HTTP `Range` fetches if an encoded header extends past the initial tail probe.
const MAX_7Z_HEADER_REQUESTS: usize = 16;
/// Extra chunk size when an encoded header exceeds the initial 64 KiB tail window.
const EXTRA_READ_CHUNK: u64 = 256 * 1024;
/// Decoder memory limit in KiB (64 MiB: comfortably holds `sevenz-rust2`'s default 8 MiB LZMA header dictionary).
const SEVENZ_DECODE_MEM_LIMIT_KB: usize = 64 * 1024;
/// Buffer size for streaming extracted bytes from `BlockDecoder` to disk.
const DECOMPRESS_BUFFER_BYTES: usize = 256 * 1024;

/// Byte range of one compression block in the remote `.7z` archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RemoteSevenZBlock {
    pub index: usize,
    pub start: u64,
    pub len: u64,
}

/// One downloadable file entry from a remote `.7z` header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RemoteSevenZEntry {
    pub index: usize,
    pub path: String,
    pub uncompressed_size: u64,
    pub block_index: Option<usize>,
    pub modified: Option<SystemTime>,
}

/// Parsed `.7z` metadata and block layout for peeking and selective block download.
#[derive(Debug, Clone)]
pub(crate) struct RemoteSevenZIndex {
    pub archive_size: u64,
    pub archive: Archive,
    pub entries: Vec<RemoteSevenZEntry>,
    pub blocks: HashMap<usize, RemoteSevenZBlock>,
    /// True when selective download can fetch a strict subset of blocks (non-solid or multi-block solid).
    pub selectable: bool,
}

/// Fetches and parses a remote `.7z` archive header via HTTP `Range` requests.
pub(crate) fn fetch_index_with_headers(
    client: &Client,
    url: &str,
    headers: &HeaderMap,
    expected_total: Option<u64>,
    cancel: &CancelToken,
) -> Result<RemoteSevenZIndex, PeekError> {
    let total = expected_total
        .filter(|&size| size >= SEVENZ_START_HEADER_LEN)
        .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;

    // Request 1: 32-byte Start Header.
    let (start_bytes, confirmed_total) = fetch_range(
        client,
        url,
        headers,
        0,
        SEVENZ_START_HEADER_LEN - 1,
        Some(total),
        cancel,
    )?;
    if start_bytes.len() < SEVENZ_START_HEADER_LEN as usize
        || &start_bytes[0..6] != SEVENZ_SIG
        || start_bytes[6] != 0
    {
        return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
    }
    let expected_start_crc = read_u32_le(&start_bytes, 8);
    if crc32_ieee(&start_bytes[12..32]) != expected_start_crc {
        return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
    }
    let next_header_offset = read_u64_le(&start_bytes, 12);
    let next_header_size = read_u64_le(&start_bytes, 20);
    if next_header_size == 0 {
        return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
    }
    if next_header_size > MAX_7Z_HEADER_FETCH_BYTES {
        return Err(PeekError::Fallback(
            RemoteZipFallback::CentralDirectoryTooLarge,
        ));
    }
    let header_pos = SEVENZ_START_HEADER_LEN
        .checked_add(next_header_offset)
        .filter(|&pos| pos <= confirmed_total)
        .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
    let header_end = header_pos
        .checked_add(next_header_size)
        .filter(|&end| end <= confirmed_total)
        .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;

    let mut chunks = vec![(0, start_bytes)];
    let mut bytes_fetched = SEVENZ_START_HEADER_LEN;

    // Request 2: tail probe covering both the encoded header stream and the Next Header stub in one round trip.
    let (fetch_start, fetch_end_inclusive) =
        if header_end == confirmed_total && next_header_size < TAIL_PROBE_BYTES {
            let tail_start = confirmed_total
                .saturating_sub(TAIL_PROBE_BYTES)
                .max(SEVENZ_START_HEADER_LEN);
            (tail_start, confirmed_total - 1)
        } else {
            (header_pos, header_end - 1)
        };
    if fetch_start <= fetch_end_inclusive {
        let missing = missing_subranges(fetch_start, fetch_end_inclusive + 1, &chunks);
        for (miss_start, miss_end) in missing {
            let (slice, _) = fetch_range(
                client,
                url,
                headers,
                miss_start,
                miss_end - 1,
                Some(confirmed_total),
                cancel,
            )?;
            bytes_fetched = bytes_fetched.saturating_add(slice.len() as u64);
            insert_chunk(&mut chunks, miss_start, slice);
        }
    }

    let mut reader = RangeSevenZReader {
        client,
        url,
        headers,
        total_len: confirmed_total,
        position: 0,
        chunks,
        bytes_fetched,
        requests: 2,
        cancel,
        last_error: None,
    };

    let archive = match Archive::read_with_memory_limit(
        &mut reader,
        &Password::empty(),
        SEVENZ_DECODE_MEM_LIMIT_KB,
    ) {
        Ok(archive) => archive,
        Err(error) => {
            if let Some(peek_error) = reader.last_error {
                return Err(peek_error);
            }
            return Err(PeekError::Fallback(map_sevenz_peek_error(error)));
        }
    };

    build_index(confirmed_total, archive)
}

fn map_sevenz_peek_error(error: SevenZError) -> RemoteZipFallback {
    match error {
        SevenZError::PasswordRequired | SevenZError::MaybeBadPassword(_) => {
            RemoteZipFallback::Encrypted
        }
        SevenZError::UnsupportedCompressionMethod(_)
        | SevenZError::Unsupported(_)
        | SevenZError::ExternalUnsupported => RemoteZipFallback::UnsupportedCompression,
        SevenZError::MaxMemLimited { .. } => RemoteZipFallback::CentralDirectoryTooLarge,
        _ => RemoteZipFallback::InvalidArchive,
    }
}

fn build_index(archive_size: u64, archive: Archive) -> Result<RemoteSevenZIndex, PeekError> {
    let mut entries = Vec::new();
    let mut seen_paths = HashSet::new();
    let mut referenced_blocks: HashSet<usize> = HashSet::new();

    for (file_index, entry) in archive.files.iter().enumerate() {
        if entry.is_anti_item {
            continue;
        }
        let path = normalize_archive_path(&entry.name)?;
        if entry.is_directory {
            continue;
        }
        if archive.is_file_encrypted(file_index) {
            return Err(PeekError::Fallback(RemoteZipFallback::Encrypted));
        }
        if !seen_paths.insert(path.clone()) {
            return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
        }
        let block_index = if entry.has_stream {
            let block_idx = archive
                .stream_map
                .file_block_index
                .get(file_index)
                .copied()
                .flatten()
                .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
            referenced_blocks.insert(block_idx);
            Some(block_idx)
        } else {
            None
        };
        let modified = entry
            .has_last_modified_date
            .then(|| from_file_time(u64::from(entry.last_modified_date)))
            .flatten();
        entries.push(RemoteSevenZEntry {
            index: file_index,
            path,
            uncompressed_size: entry.size,
            block_index,
            modified,
        });
    }

    if entries.is_empty() {
        return Err(PeekError::Fallback(RemoteZipFallback::Empty));
    }

    let mut blocks = HashMap::with_capacity(referenced_blocks.len());
    let pack_sizes = archive.pack_sizes();
    let first_packs = archive.stream_map.block_first_pack_stream_index();
    let pack_offsets = archive.stream_map.pack_stream_offsets();
    let pack_base = SEVENZ_START_HEADER_LEN
        .checked_add(archive.pack_pos())
        .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;

    for &block_index in &referenced_blocks {
        let block = archive
            .blocks
            .get(block_index)
            .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
        for coder in &block.coders {
            let method = coder.encoder_method_id();
            if method == EncoderMethod::ID_AES256_SHA256 {
                return Err(PeekError::Fallback(RemoteZipFallback::Encrypted));
            }
            if !is_supported_method(method) {
                return Err(PeekError::Fallback(
                    RemoteZipFallback::UnsupportedCompression,
                ));
            }
        }
        let first_pack = *first_packs
            .get(block_index)
            .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
        let next_pack = first_packs
            .get(block_index + 1)
            .copied()
            .unwrap_or(pack_sizes.len());
        if first_pack >= next_pack || next_pack > pack_sizes.len() {
            return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
        }
        let start = pack_offsets
            .get(first_pack)
            .and_then(|offset| pack_base.checked_add(*offset))
            .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
        let mut max_end = start;
        for (pack_idx, &pack_size) in pack_sizes
            .iter()
            .enumerate()
            .take(next_pack)
            .skip(first_pack)
        {
            let stream_start = pack_offsets
                .get(pack_idx)
                .and_then(|offset| pack_base.checked_add(*offset))
                .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
            let stream_end = stream_start
                .checked_add(pack_size)
                .filter(|&end| end <= archive_size)
                .ok_or(PeekError::Fallback(RemoteZipFallback::InvalidArchive))?;
            max_end = max_end.max(stream_end);
        }
        if max_end < start {
            return Err(PeekError::Fallback(RemoteZipFallback::InvalidArchive));
        }
        blocks.insert(
            block_index,
            RemoteSevenZBlock {
                index: block_index,
                start,
                len: max_end - start,
            },
        );
    }

    let selectable = !archive.is_solid || referenced_blocks.len() >= 2;
    Ok(RemoteSevenZIndex {
        archive_size,
        archive,
        entries,
        blocks,
        selectable,
    })
}

fn is_supported_method(id: &[u8]) -> bool {
    matches!(
        id,
        EncoderMethod::ID_COPY
            | EncoderMethod::ID_LZMA
            | EncoderMethod::ID_LZMA2
            | EncoderMethod::ID_PPMD
            | EncoderMethod::ID_BZIP2
            | EncoderMethod::ID_DEFLATE
            | EncoderMethod::ID_DELTA
            | EncoderMethod::ID_BCJ_X86
            | EncoderMethod::ID_BCJ_ARM
            | EncoderMethod::ID_BCJ_ARM64
            | EncoderMethod::ID_BCJ_ARM_THUMB
            | EncoderMethod::ID_BCJ_PPC
            | EncoderMethod::ID_BCJ_IA64
            | EncoderMethod::ID_BCJ_SPARC
            | EncoderMethod::ID_BCJ_RISCV
            | EncoderMethod::ID_BCJ2
    )
}

/// Target path for one file being extracted from a downloaded `.7z` block.
pub(crate) struct BlockTarget {
    pub path: String,
    pub out_part: PathBuf,
    pub modified: Option<SystemTime>,
}

/// Decompresses only the wanted entries from one downloaded `.7z` block `.part` file.
/// Stops decoding the block as soon as all wanted entries in it have been written.
pub(crate) fn extract_block_entries_from_part(
    index: &RemoteSevenZIndex,
    block: RemoteSevenZBlock,
    part_path: &Path,
    targets: Vec<BlockTarget>,
    cancel: &CancelToken,
    mut on_extracted: impl FnMut(BlockTarget) -> Result<(), DownloadError>,
) -> Result<(), DownloadError> {
    if targets.is_empty() {
        return Ok(());
    }
    let part_file = File::open(part_path).map_err(|error| DownloadError::Folder {
        path: part_path.display().to_string(),
        detail: error.to_string(),
    })?;
    let mut reader = BlockFileReader {
        total_len: index.archive_size,
        position: 0,
        block_start: block.start,
        block_len: block.len,
        part_file,
    };
    let mut remaining: HashMap<String, BlockTarget> = targets
        .into_iter()
        .map(|target| (target.path.clone(), target))
        .collect();
    let mut failure: Option<DownloadError> = None;

    let empty_password = Password::empty();
    let decoder = BlockDecoder::new(1, block.index, &index.archive, &empty_password, &mut reader);
    let walked = decoder.for_each_entries(&mut |entry, data| {
        if entry.is_anti_item || entry.is_directory {
            return Ok(true);
        }
        let Ok(normalized) = normalize_archive_path(&entry.name) else {
            return Ok(true);
        };
        let Some(target) = remaining.remove(&normalized) else {
            return Ok(true);
        };
        if let Err(error) = stream_to_part(data, &target.out_part, &target.path, cancel) {
            let _ = std::fs::remove_file(&target.out_part);
            failure = Some(error);
            return Err(SevenZError::Other("stopped".into()));
        }
        if let Err(error) = on_extracted(target) {
            failure = Some(error);
            return Err(SevenZError::Other("stopped".into()));
        }
        Ok(!remaining.is_empty())
    });

    if let Some(error) = failure {
        return Err(error);
    }
    if let Err(error) = walked {
        let first_file = remaining
            .keys()
            .next()
            .cloned()
            .unwrap_or_else(|| "archive".to_owned());
        return Err(match error {
            SevenZError::Io(io_err, _) if io_err.kind() != io::ErrorKind::InvalidData => {
                DownloadError::Folder {
                    path: first_file,
                    detail: io_err.to_string(),
                }
            }
            _ => DownloadError::Damaged { file: first_file },
        });
    }
    if let Some(missing) = remaining.into_keys().next() {
        return Err(DownloadError::Damaged { file: missing });
    }
    Ok(())
}

fn stream_to_part(
    data: &mut dyn Read,
    out_part: &Path,
    entry_label: &str,
    cancel: &CancelToken,
) -> Result<(), DownloadError> {
    let mut out = File::create(out_part).map_err(|error| DownloadError::Folder {
        path: out_part.display().to_string(),
        detail: error.to_string(),
    })?;
    let mut buffer = vec![0u8; DECOMPRESS_BUFFER_BYTES];
    loop {
        if cancel.is_cancelled() {
            return Err(DownloadError::YtDlp {
                error: PreviewError::Cancelled,
            });
        }
        let read = match data.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => {
                return Err(if error.kind() == io::ErrorKind::InvalidData {
                    DownloadError::Damaged {
                        file: entry_label.to_owned(),
                    }
                } else {
                    DownloadError::Folder {
                        path: out_part.display().to_string(),
                        detail: error.to_string(),
                    }
                });
            }
        };
        out.write_all(&buffer[..read])
            .map_err(|error| DownloadError::Folder {
                path: out_part.display().to_string(),
                detail: error.to_string(),
            })?;
    }
    out.flush().map_err(|error| DownloadError::Folder {
        path: out_part.display().to_string(),
        detail: error.to_string(),
    })
}

/// `Read + Seek` view serving cached header chunks and fetching missing header spans on demand within strict caps.
struct RangeSevenZReader<'a> {
    client: &'a Client,
    url: &'a str,
    headers: &'a HeaderMap,
    total_len: u64,
    position: u64,
    chunks: Vec<(u64, Vec<u8>)>,
    bytes_fetched: u64,
    requests: usize,
    cancel: &'a CancelToken,
    last_error: Option<PeekError>,
}

impl RangeSevenZReader<'_> {
    fn ensure_available(&mut self, offset: u64) -> io::Result<()> {
        let covered = self.chunks.iter().any(|(start, data)| {
            let end = start.saturating_add(data.len() as u64);
            offset >= *start && offset < end
        });
        if covered {
            return Ok(());
        }
        if self.requests >= MAX_7Z_HEADER_REQUESTS
            || self.bytes_fetched >= MAX_7Z_HEADER_FETCH_BYTES
        {
            self.last_error = Some(PeekError::Fallback(
                RemoteZipFallback::CentralDirectoryTooLarge,
            ));
            return Err(io::Error::other("7z header fetch budget exceeded"));
        }
        let budget = MAX_7Z_HEADER_FETCH_BYTES - self.bytes_fetched;
        let want_end = offset
            .saturating_add(EXTRA_READ_CHUNK.min(budget))
            .min(self.total_len);
        let missing = missing_subranges(offset, want_end, &self.chunks);
        let Some((miss_start, miss_end)) = missing.into_iter().next() else {
            return Ok(());
        };
        if miss_start >= miss_end {
            return Ok(());
        }
        self.requests += 1;
        match fetch_range(
            self.client,
            self.url,
            self.headers,
            miss_start,
            miss_end - 1,
            Some(self.total_len),
            self.cancel,
        ) {
            Ok((slice, _)) => {
                self.bytes_fetched = self.bytes_fetched.saturating_add(slice.len() as u64);
                insert_chunk(&mut self.chunks, miss_start, slice);
                Ok(())
            }
            Err(error) => {
                self.last_error = Some(error);
                Err(io::Error::other("7z range request failed"))
            }
        }
    }
}

impl Read for RangeSevenZReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.total_len || buf.is_empty() {
            return Ok(0);
        }
        self.ensure_available(self.position)?;
        let max_len = (self.total_len - self.position).min(buf.len() as u64) as usize;
        let read = read_chunks_at(&self.chunks, self.position, &mut buf[..max_len])?;
        self.position += read as u64;
        Ok(read)
    }
}

impl Seek for RangeSevenZReader<'_> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        seek_virtual(&mut self.position, self.total_len, pos)
    }
}

/// `Read + Seek` view serving only one downloaded block's `.part` file at `[block_start, block_start + block_len)`.
struct BlockFileReader {
    total_len: u64,
    position: u64,
    block_start: u64,
    block_len: u64,
    part_file: File,
}

impl Read for BlockFileReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.total_len || buf.is_empty() {
            return Ok(0);
        }
        let block_end = self.block_start.saturating_add(self.block_len);
        if self.position < self.block_start || self.position >= block_end {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "read outside downloaded 7z block",
            ));
        }
        let local = self.position - self.block_start;
        let allowed = (block_end - self.position).min(buf.len() as u64) as usize;
        self.part_file.seek(SeekFrom::Start(local))?;
        let read = self.part_file.read(&mut buf[..allowed])?;
        self.position += read as u64;
        Ok(read)
    }
}

impl Seek for BlockFileReader {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        seek_virtual(&mut self.position, self.total_len, pos)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Cursor;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

    use sevenz_rust2::{ArchiveEntry, ArchiveWriter, EncoderConfiguration, EncoderMethod};

    use super::*;
    use crate::browser::look;
    use crate::hosts::test_server::{Reply, TestServer};
    use crate::metadata::{DirectDetails, FileContents, VideoInfo};
    use crate::remote_zip::{RemoteZipInspectOutcome, inspect_video, tests::make_range_server};

    fn make_counting_range_server(
        bytes: Vec<u8>,
    ) -> (TestServer, Arc<AtomicU64>, Arc<AtomicUsize>) {
        let served = Arc::new(AtomicU64::new(0));
        let requests = Arc::new(AtomicUsize::new(0));
        let served_c = Arc::clone(&served);
        let req_c = Arc::clone(&requests);
        let server = TestServer::start(move |request| {
            req_c.fetch_add(1, Ordering::SeqCst);
            let Some(range) = request.header("range") else {
                served_c.fetch_add(bytes.len() as u64, Ordering::SeqCst);
                return Reply::new(200, bytes.clone())
                    .with("Content-Type", "application/x-7z-compressed")
                    .with("Accept-Ranges", "bytes");
            };
            let span = range.strip_prefix("bytes=").unwrap();
            let (s, e) = span.split_once('-').unwrap();
            let start = s.parse::<usize>().unwrap();
            let end = e
                .parse::<usize>()
                .unwrap_or(bytes.len() - 1)
                .min(bytes.len() - 1);
            let slice = bytes[start..=end].to_vec();
            served_c.fetch_add(slice.len() as u64, Ordering::SeqCst);
            Reply::new(206, slice)
                .with("Content-Type", "application/x-7z-compressed")
                .with("Accept-Ranges", "bytes")
                .with(
                    "Content-Range",
                    format!("bytes {start}-{end}/{}", bytes.len()),
                )
        });
        (server, served, requests)
    }

    fn base_7z_video(url: String, size: u64) -> VideoInfo {
        VideoInfo {
            site: "127.0.0.1".to_owned(),
            site_name: "127.0.0.1".to_owned(),
            video_id: "7z-1".to_owned(),
            url,
            title: "bundle.7z".to_owned(),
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

    fn pseudo_random(len: usize, seed: u32) -> Vec<u8> {
        let mut x = seed.max(1);
        (0..len)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                (x & 0xFF) as u8
            })
            .collect()
    }

    pub(crate) fn build_non_solid_7z(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = ArchiveWriter::new(Cursor::new(Vec::new())).unwrap();
        writer.set_content_methods(vec![EncoderConfiguration::new(EncoderMethod::COPY)]);
        for (name, data) in files {
            writer
                .push_archive_entry(ArchiveEntry::new_file(name), Some(*data))
                .unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    pub(crate) fn build_solid_7z(blocks: &[Vec<(&str, &[u8])>]) -> Vec<u8> {
        let mut writer = ArchiveWriter::new(Cursor::new(Vec::new())).unwrap();
        writer.set_content_methods(vec![EncoderConfiguration::new(EncoderMethod::COPY)]);
        for block in blocks {
            let entries: Vec<ArchiveEntry> = block
                .iter()
                .map(|(name, _)| ArchiveEntry::new_file(name))
                .collect();
            let readers: Vec<sevenz_rust2::SourceReader<Cursor<Vec<u8>>>> = block
                .iter()
                .map(|(_, data)| sevenz_rust2::SourceReader::new(Cursor::new(data.to_vec())))
                .collect();
            writer.push_archive_entries(entries, readers).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn build_encrypted_7z(encrypt_header: bool) -> Vec<u8> {
        let mut writer = ArchiveWriter::new(Cursor::new(Vec::new())).unwrap();
        writer.set_encrypt_header(encrypt_header);
        writer.set_content_methods(vec![
            sevenz_rust2::encoder_options::AesEncoderOptions::new(Password::from("secret")).into(),
            EncoderMethod::LZMA2.into(),
        ]);
        writer
            .push_archive_entry(
                ArchiveEntry::new_file("secret.txt"),
                Some(&b"top secret"[..]),
            )
            .unwrap();
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn peeks_non_solid_7z_in_two_range_requests_and_extracts_selected_block() {
        let big = pseudo_random(300_000, 42);
        let archive = build_non_solid_7z(&[
            ("docs/readme.txt", b"hello 7z remote!"),
            ("huge/blob.bin", &big),
            ("meta/info.json", br#"{"ok":true}"#),
        ]);
        let total = archive.len() as u64;
        let (server, served, requests) = make_counting_range_server(archive.clone());
        let mut video = base_7z_video(server.url("/bundle.7z"), total);

        let outcome = inspect_video(&mut video, None, &CancelToken::new()).unwrap();
        assert!(matches!(outcome, RemoteZipInspectOutcome::Inspected { .. }));
        assert_eq!(
            requests.load(Ordering::SeqCst),
            2,
            "must peek in 2 Range requests"
        );
        assert!(served.load(Ordering::SeqCst) < total / 3);
        assert_eq!(video.shared_files.len(), 3);
        assert_eq!(
            video.direct.as_ref().unwrap().remote_archive_selectable,
            Some(true)
        );
        assert!(video.direct.as_ref().unwrap().remote_zip_inspected);

        let client = look::client().unwrap();
        let index = fetch_index_with_headers(
            &client,
            &server.url("/bundle.7z"),
            &HeaderMap::new(),
            Some(total),
            &CancelToken::new(),
        )
        .unwrap();
        let entry = index
            .entries
            .iter()
            .find(|e| e.path == "docs/readme.txt")
            .unwrap();
        let block = index.blocks[&entry.block_index.unwrap()];
        let folder = tempfile::tempdir().unwrap();
        let part_path = folder.path().join("block.part");
        let out_path = folder.path().join("readme.part");
        std::fs::write(
            &part_path,
            &archive[block.start as usize..(block.start + block.len) as usize],
        )
        .unwrap();
        extract_block_entries_from_part(
            &index,
            block,
            &part_path,
            vec![BlockTarget {
                path: entry.path.clone(),
                out_part: out_path.clone(),
                modified: entry.modified,
            }],
            &CancelToken::new(),
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(std::fs::read(&out_path).unwrap(), b"hello 7z remote!");
    }

    #[test]
    fn peeks_multi_block_solid_7z_as_selectable_and_single_block_solid_as_read_only() {
        let big = pseudo_random(200_000, 99);
        let multi = build_solid_7z(&[
            vec![("a/one.txt", b"first"), ("a/two.txt", b"second")],
            vec![("b/big.bin", &big), ("b/three.txt", b"third")],
        ]);
        let multi_len = multi.len() as u64;
        let (multi_server, _) = make_range_server(multi);
        let mut multi_video = base_7z_video(multi_server.url("/multi.7z"), multi_len);
        assert!(matches!(
            inspect_video(&mut multi_video, None, &CancelToken::new()).unwrap(),
            RemoteZipInspectOutcome::Inspected { .. }
        ));
        assert_eq!(multi_video.shared_files.len(), 4);
        assert_eq!(
            multi_video
                .direct
                .as_ref()
                .unwrap()
                .remote_archive_selectable,
            Some(true)
        );

        let single = build_solid_7z(&[vec![
            ("one.txt", b"alpha"),
            ("two.txt", b"beta"),
            ("three.txt", b"gamma"),
        ]]);
        let single_len = single.len() as u64;
        let (single_server, _) = make_range_server(single);
        let mut single_video = base_7z_video(single_server.url("/single.7z"), single_len);
        assert!(matches!(
            inspect_video(&mut single_video, None, &CancelToken::new()).unwrap(),
            RemoteZipInspectOutcome::Inspected { .. }
        ));
        assert_eq!(single_video.shared_files.len(), 3);
        assert_eq!(
            single_video
                .direct
                .as_ref()
                .unwrap()
                .remote_archive_selectable,
            Some(false)
        );
    }

    #[test]
    fn falls_back_on_encrypted_header_encrypted_content_and_no_range_7z() {
        let enc_hdr = build_encrypted_7z(true);
        let (enc_hdr_srv, _) = make_range_server(enc_hdr.clone());
        let mut v_hdr = base_7z_video(enc_hdr_srv.url("/hdr.7z"), enc_hdr.len() as u64);
        assert_eq!(
            inspect_video(&mut v_hdr, None, &CancelToken::new()).unwrap(),
            RemoteZipInspectOutcome::Fallback {
                reason: RemoteZipFallback::Encrypted
            }
        );
        assert!(!v_hdr.direct.as_ref().unwrap().remote_zip_inspectable);

        let enc_content = build_encrypted_7z(false);
        let (enc_content_srv, _) = make_range_server(enc_content.clone());
        let mut v_content =
            base_7z_video(enc_content_srv.url("/body.7z"), enc_content.len() as u64);
        assert_eq!(
            inspect_video(&mut v_content, None, &CancelToken::new()).unwrap(),
            RemoteZipInspectOutcome::Fallback {
                reason: RemoteZipFallback::Encrypted
            }
        );
        assert!(!v_content.direct.as_ref().unwrap().remote_zip_inspectable);

        let plain = build_non_solid_7z(&[("a.txt", b"hello")]);
        let plain_len = plain.len() as u64;
        let no_range = TestServer::start(move |_| {
            Reply::new(200, plain.clone()).with("Content-Type", "application/x-7z-compressed")
        });
        let mut v_no_range = base_7z_video(no_range.url("/plain.7z"), plain_len);
        assert_eq!(
            inspect_video(&mut v_no_range, None, &CancelToken::new()).unwrap(),
            RemoteZipInspectOutcome::Fallback {
                reason: RemoteZipFallback::RangeNotSupported
            }
        );
        assert!(!v_no_range.direct.as_ref().unwrap().remote_zip_inspectable);
    }

    #[test]
    fn strips_credentials_on_cross_origin_redirect_for_7z() {
        let archive = build_non_solid_7z(&[("ok.txt", b"redirected 7z")]);
        let total = archive.len() as u64;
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
            let end = e.parse::<usize>().unwrap().min(archive.len() - 1);
            Reply::new(206, archive[start..=end].to_vec())
                .with("Accept-Ranges", "bytes")
                .with(
                    "Content-Range",
                    format!("bytes {start}-{end}/{}", archive.len()),
                )
        });
        let target_url = target.url("/final.7z");
        let origin_cookie = Arc::new(std::sync::Mutex::new(None::<String>));
        let origin_auth = Arc::new(std::sync::Mutex::new(None::<String>));
        let oc = Arc::clone(&origin_cookie);
        let oa = Arc::clone(&origin_auth);
        let origin = TestServer::start(move |request| {
            *oc.lock().unwrap() = request.header("cookie").map(str::to_owned);
            *oa.lock().unwrap() = request.header("authorization").map(str::to_owned);
            Reply::new(302, Vec::<u8>::new()).with("Location", target_url.clone())
        });

        let client = look::client().unwrap();
        let mut headers = HeaderMap::new();
        headers.insert(reqwest::header::COOKIE, "sid=secret".parse().unwrap());
        headers.insert(
            reqwest::header::AUTHORIZATION,
            "Bearer token".parse().unwrap(),
        );
        let index = fetch_index_with_headers(
            &client,
            &origin.url("/start.7z"),
            &headers,
            Some(total),
            &CancelToken::new(),
        )
        .unwrap();
        assert_eq!(index.entries.len(), 1);
        assert_eq!(origin_cookie.lock().unwrap().as_deref(), Some("sid=secret"));
        assert_eq!(origin_auth.lock().unwrap().as_deref(), Some("Bearer token"));
        assert!(target_cookie.lock().unwrap().is_none());
        assert!(target_auth.lock().unwrap().is_none());
    }
}
