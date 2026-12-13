//! HTTP `Range` parsing and bounded chunked file reads for `preview://`.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// Maximum bytes served in a single open-ended range chunk (2 MiB) so Chromium `<video>` seeks never spike RAM.
pub const MAX_RANGE_CHUNK: u64 = 2 * 1024 * 1024;
/// Full-body read limit when a client omits `Range` on non-chunked files or small assets (8 MiB).
pub const MAX_FULL_READ: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParsedRange {
    /// Complete byte range `[start, end]` inclusive.
    Span { start: u64, end: u64 },
    /// Malformed or unsatisfiable range (`416 Range Not Satisfiable`).
    Unsatisfiable,
}

/// Parses a single HTTP `Range: bytes=...` header against a resource of `total` bytes.
pub fn parse_range(header: &str, total: u64) -> Option<ParsedRange> {
    let spec = header.trim().strip_prefix("bytes=")?;
    // Handle multi-range headers cleanly by refusing or taking the first range; WebView2 always asks for one range.
    let first = spec.split(',').next()?.trim();
    let (left, right) = first.split_once('-')?;
    if total == 0 {
        return Some(ParsedRange::Unsatisfiable);
    }
    if left.is_empty() {
        let suffix: u64 = right.trim().parse().ok()?;
        if suffix == 0 {
            return Some(ParsedRange::Unsatisfiable);
        }
        let take = suffix.min(total);
        return Some(ParsedRange::Span {
            start: total - take,
            end: total - 1,
        });
    }
    let start: u64 = left.trim().parse().ok()?;
    if start >= total {
        return Some(ParsedRange::Unsatisfiable);
    }
    let requested_end = if right.trim().is_empty() {
        start
            .saturating_add(MAX_RANGE_CHUNK.saturating_sub(1))
            .min(total - 1)
    } else {
        let end: u64 = right.trim().parse().ok()?;
        if end < start {
            return Some(ParsedRange::Unsatisfiable);
        }
        end.min(total - 1)
    };
    let capped_end = requested_end.min(start.saturating_add(MAX_RANGE_CHUNK.saturating_sub(1)));
    Some(ParsedRange::Span {
        start,
        end: capped_end,
    })
}

/// Reads `[start, end]` inclusive from `path`.
pub fn read_span(path: &Path, start: u64, end: u64) -> std::io::Result<Vec<u8>> {
    let len = end.saturating_sub(start).saturating_add(1);
    let cap = usize::try_from(len.min(MAX_RANGE_CHUNK)).unwrap_or(0);
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(start))?;
    let mut buf = Vec::with_capacity(cap);
    (&mut file).take(len).read_to_end(&mut buf)?;
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_open_closed_suffix_and_unsatisfiable_ranges() {
        assert_eq!(
            parse_range("bytes=0-99", 1000),
            Some(ParsedRange::Span { start: 0, end: 99 })
        );
        assert_eq!(
            parse_range("bytes=500-", 1000),
            Some(ParsedRange::Span {
                start: 500,
                end: 999
            })
        );
        assert_eq!(
            parse_range("bytes=-120", 1000),
            Some(ParsedRange::Span {
                start: 880,
                end: 999
            })
        );
        assert_eq!(
            parse_range("bytes=0-", 10 * 1024 * 1024),
            Some(ParsedRange::Span {
                start: 0,
                end: MAX_RANGE_CHUNK - 1
            })
        );
        assert_eq!(
            parse_range("bytes=1000-", 1000),
            Some(ParsedRange::Unsatisfiable)
        );
        assert_eq!(
            parse_range("bytes=10-5", 100),
            Some(ParsedRange::Unsatisfiable)
        );
        assert_eq!(
            parse_range("bytes=0-0", 0),
            Some(ParsedRange::Unsatisfiable)
        );
    }
}
