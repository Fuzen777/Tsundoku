//! Whether an answer is strictly the file asked for, before any of it is read: the one rule for a file someone else
//! started (the check window's offers, `file_runner`) and for a download the browser offers (`browser::look`). Only
//! the answer's status and headers count.

use reqwest::StatusCode;
use reqwest::header::{CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, HeaderMap};

/// Why an answer isn't strictly the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotTheFile {
    /// Neither a success nor, when continuing, the part asked for: its status.
    Status(u16),
    /// A success that doesn't say its size.
    NoSize,
    /// A web page instead of the file.
    Page,
    /// Another size than the one already known.
    OtherSize { expected: u64, total: u64 },
}

/// The whole file's size when the answer is strictly the file: a success, or the part asked for from `offset`, that
/// isn't a web page, with its whole size given, and that size `expected` when it's known. A check only a person can
/// pass is never one: it answers 403 or 503 with a page.
pub(crate) fn strictly_the_file(
    status: StatusCode,
    headers: &HeaderMap,
    offset: u64,
    expected: Option<u64>,
) -> Result<u64, NotTheFile> {
    let header = |name| headers.get(name).and_then(|value| value.to_str().ok());
    let total = match status {
        StatusCode::OK => header(CONTENT_LENGTH).and_then(|value| value.trim().parse().ok()),
        StatusCode::PARTIAL_CONTENT if offset > 0 => header(CONTENT_RANGE).and_then(|range| {
            let (start, total) = range.trim().strip_prefix("bytes ")?.split_once('-')?;
            let total = total.rsplit_once('/')?.1.trim().parse::<u64>().ok()?;
            (start.trim().parse::<u64>().ok()? == offset).then_some(total)
        }),
        _ => return Err(NotTheFile::Status(status.as_u16())),
    }
    .ok_or(NotTheFile::NoSize)?;
    if is_page(headers) {
        return Err(NotTheFile::Page);
    }
    match expected {
        Some(expected) if expected != total => Err(NotTheFile::OtherSize { expected, total }),
        _ => Ok(total),
    }
}

/// Whether the response headers claim an HTML or XHTML web page rather than a file.
pub(crate) fn is_page(headers: &HeaderMap) -> bool {
    headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|kind| {
            let kind = kind.trim().to_ascii_lowercase();
            kind.starts_with("text/html") || kind.starts_with("application/xhtml+xml")
        })
}

#[cfg(test)]
mod tests {
    use reqwest::header::HeaderValue;

    use super::*;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        pairs
            .iter()
            .map(|(name, value)| {
                (
                    reqwest::header::HeaderName::from_static(name),
                    HeaderValue::from_static(value),
                )
            })
            .collect()
    }

    #[test]
    fn takes_only_strictly_the_file() {
        let file = headers(&[
            ("content-length", "1024"),
            ("content-type", "application/zip"),
        ]);
        assert_eq!(strictly_the_file(StatusCode::OK, &file, 0, None), Ok(1024));
        assert_eq!(
            strictly_the_file(StatusCode::OK, &file, 0, Some(1024)),
            Ok(1024)
        );
        assert_eq!(
            strictly_the_file(StatusCode::OK, &file, 0, Some(2048)),
            Err(NotTheFile::OtherSize {
                expected: 2048,
                total: 1024
            })
        );
        assert_eq!(
            strictly_the_file(StatusCode::GONE, &file, 0, None),
            Err(NotTheFile::Status(410))
        );
        assert_eq!(
            strictly_the_file(
                StatusCode::OK,
                &headers(&[("content-type", "application/zip")]),
                0,
                None
            ),
            Err(NotTheFile::NoSize)
        );
        assert_eq!(
            strictly_the_file(
                StatusCode::OK,
                &headers(&[
                    ("content-length", "300"),
                    ("content-type", "Text/HTML; charset=utf-8")
                ]),
                0,
                None
            ),
            Err(NotTheFile::Page)
        );
        // A part only when it was asked for, and only the part asked.
        let part = headers(&[
            ("content-range", "bytes 100-1023/1024"),
            ("content-length", "924"),
        ]);
        assert_eq!(
            strictly_the_file(StatusCode::PARTIAL_CONTENT, &part, 100, Some(1024)),
            Ok(1024)
        );
        assert_eq!(
            strictly_the_file(StatusCode::PARTIAL_CONTENT, &part, 0, None),
            Err(NotTheFile::Status(206))
        );
        assert_eq!(
            strictly_the_file(StatusCode::PARTIAL_CONTENT, &part, 50, None),
            Err(NotTheFile::NoSize)
        );
    }
}
