//! Mid-download URL refresh (Relink): probes a replacement URL (and optional in-memory headers/cookies) for a
//! paused or failed direct HTTP or single-file host download, requiring HTTP Range support and an exact byte-size
//! match before swapping the URL so partial bytes on disk are preserved and resumed.
//!
//! Privacy: cookies, referers, and custom headers stay in memory only and are never written to SQLite, settings,
//! backups, or logs.

use std::fmt;

use reqwest::StatusCode;
use reqwest::header::{
    ACCEPT_ENCODING, CONTENT_LENGTH, CONTENT_RANGE, HeaderMap, HeaderName, HeaderValue, LOCATION,
    RANGE,
};
use serde::Deserialize;
use ts_rs::TS;

use super::direct_runner::{
    BrowserCookies, FORBIDDEN_HEADER_NAMES, build_request_headers, host_label, set_cookie_header,
};
use super::file_answer;
use super::{DownloadError, QueueItem, QueueState};
use crate::browser::{SentHeader, look};
use crate::browsers::{self, CookieSource};
use crate::cancel::CancelToken;
use crate::debug_log::{self, Area};
use crate::hosts::{self, Host};
use crate::passwords::Password;

/// IPC input for refreshing the download URL (and optional in-memory headers) of a paused or failed single-file
/// download while preserving its partial file on disk.
#[derive(Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RelinkOptions {
    pub url: String,
    #[serde(default)]
    pub cookie: Option<String>,
    #[serde(default)]
    pub referer: Option<String>,
    #[serde(default)]
    pub extra_headers: Option<String>,
}

impl fmt::Debug for RelinkOptions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RelinkOptions")
            .field("host", &host_label(&self.url))
            .field(
                "has_cookie",
                &self.cookie.as_deref().is_some_and(|v| !v.trim().is_empty()),
            )
            .field(
                "has_referer",
                &self
                    .referer
                    .as_deref()
                    .is_some_and(|v| !v.trim().is_empty()),
            )
            .field(
                "has_extra_headers",
                &self
                    .extra_headers
                    .as_deref()
                    .is_some_and(|v| !v.trim().is_empty()),
            )
            .finish()
    }
}

/// What a verified relink probe resolved to.
pub(super) enum VerifiedRelink {
    FileHost {
        url: String,
        site: String,
        site_name: String,
        video_id: String,
        size: u64,
    },
    Direct {
        url: String,
        size: u64,
        headers: Vec<SentHeader>,
        preserve_headers: bool,
        same_origin: bool,
    },
}

/// Snapshot of queue item state taken under the queue lock before probing over the network.
pub(super) struct ProbeContext {
    pub old_url: String,
    pub old_browser: Option<String>,
    pub old_store_id: Option<String>,
    pub expected_size: u64,
    pub password: Option<Password>,
    pub effective_cookie_source: Option<CookieSource>,
    pub existing_headers: Vec<SentHeader>,
    pub existing_preserve_headers: bool,
    pub browser_cookies: Option<std::sync::Arc<dyn BrowserCookies>>,
}

/// Whether `item` supports mid-download URL refresh (paused/failed direct HTTP or single-file host download).
pub(super) fn is_eligible(item: &QueueItem) -> bool {
    if !matches!(item.state, QueueState::Stopped | QueueState::Failed) {
        return false;
    }
    if item.result.is_some() || item.unpack_files.is_some() {
        return false;
    }
    if item.video.post.is_some() || item.preset.is_some() {
        return false;
    }
    if item.direct.is_some() {
        return true;
    }
    item.video.files.is_some_and(|files| files.count == 1) && item.video.shared_files.len() <= 1
}

/// Known expected whole-file byte size for `item`, required to safely verify a relink target.
pub(super) fn expected_size(item: &QueueItem) -> Option<u64> {
    item.direct
        .as_ref()
        .and_then(|direct| direct.expected_size)
        .filter(|&size| size > 0)
        .or_else(|| {
            item.video
                .files
                .map(|files| files.bytes)
                .filter(|&size| size > 0)
        })
        .or_else(|| {
            item.progress
                .as_ref()
                .and_then(|progress| progress.total_bytes)
                .filter(|&size| size > 0)
        })
}

/// Parses optional Cookie, Referer, and line-delimited extra headers into `SentHeader` entries without ever placing
/// header values inside error messages.
pub(super) fn parse_user_headers(
    options: &RelinkOptions,
) -> Result<Vec<SentHeader>, DownloadError> {
    let mut parsed = Vec::new();
    if let Some(cookie) = options.cookie.as_deref() {
        let trimmed = cookie.trim();
        if !trimmed.is_empty() {
            if trimmed.contains(['\r', '\n']) {
                return Err(DownloadError::RelinkInvalidHeader {
                    detail: "cookie contains line breaks".to_owned(),
                });
            }
            if HeaderValue::from_str(trimmed).is_err() {
                return Err(DownloadError::RelinkInvalidHeader {
                    detail: "cookie contains invalid characters".to_owned(),
                });
            }
            parsed.push(SentHeader {
                name: "cookie".to_owned(),
                value: trimmed.to_owned(),
            });
        }
    }
    if let Some(referer) = options.referer.as_deref() {
        let trimmed = referer.trim();
        if !trimmed.is_empty() {
            if trimmed.contains(['\r', '\n']) {
                return Err(DownloadError::RelinkInvalidHeader {
                    detail: "referer contains line breaks".to_owned(),
                });
            }
            if HeaderValue::from_str(trimmed).is_err() {
                return Err(DownloadError::RelinkInvalidHeader {
                    detail: "referer contains invalid characters".to_owned(),
                });
            }
            parsed.push(SentHeader {
                name: "referer".to_owned(),
                value: trimmed.to_owned(),
            });
        }
    }
    if let Some(extra) = options.extra_headers.as_deref() {
        for (index, raw_line) in extra.lines().enumerate() {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }
            let line_number = index + 1;
            let Some((raw_name, raw_value)) = line.split_once(':') else {
                return Err(DownloadError::RelinkInvalidHeader {
                    detail: format!("line {line_number} must use Header-Name: value format"),
                });
            };
            let name = raw_name.trim();
            let value = raw_value.trim();
            if name.is_empty() || value.is_empty() {
                return Err(DownloadError::RelinkInvalidHeader {
                    detail: format!("line {line_number} has an empty header name or value"),
                });
            }
            let lower = name.to_ascii_lowercase();
            if FORBIDDEN_HEADER_NAMES.contains(&lower.as_str()) {
                return Err(DownloadError::RelinkInvalidHeader {
                    detail: format!("line {line_number} uses a reserved header ({lower})"),
                });
            }
            if HeaderName::from_bytes(lower.as_bytes()).is_err() {
                return Err(DownloadError::RelinkInvalidHeader {
                    detail: format!("line {line_number} has an invalid header name"),
                });
            }
            if HeaderValue::from_str(value).is_err() {
                return Err(DownloadError::RelinkInvalidHeader {
                    detail: format!("line {line_number} has invalid characters in its value"),
                });
            }
            // Replace earlier entry with the same header name (e.g. Cookie/Referer also given above).
            parsed.retain(|entry| !entry.name.eq_ignore_ascii_case(&lower));
            parsed.push(SentHeader {
                name: lower,
                value: value.to_owned(),
            });
        }
    }
    Ok(parsed)
}

/// Merges carried same-origin headers with user-supplied overrides (user values win case-insensitively).
pub(super) fn merge_headers(carried: &[SentHeader], user: &[SentHeader]) -> Vec<SentHeader> {
    let mut merged: Vec<SentHeader> = carried
        .iter()
        .filter(|entry| {
            !user
                .iter()
                .any(|override_entry| override_entry.name.eq_ignore_ascii_case(&entry.name))
        })
        .cloned()
        .collect();
    merged.extend(user.iter().cloned());
    merged
}

/// Parses `Content-Range: bytes 0-<end>/<total>` and returns `<total>` when it starts at byte 0 and is > 0.
pub(super) fn parse_zero_byte_content_range(headers: &HeaderMap) -> Option<u64> {
    let raw = headers.get(CONTENT_RANGE)?.to_str().ok()?.trim();
    let rest = raw
        .get(..6)
        .filter(|prefix| prefix.eq_ignore_ascii_case("bytes "))
        .and_then(|_| raw.get(6..))?;
    let (range_part, total_part) = rest.rsplit_once('/')?;
    let (start_part, _end_part) = range_part.split_once('-')?;
    let start = start_part.trim().parse::<u64>().ok()?;
    let total = total_part.trim().parse::<u64>().ok()?;
    (start == 0 && total > 0).then_some(total)
}

/// Validates a `Range: bytes=0-0` probe response against the download's expected byte size.
pub(super) fn validate_range_response(
    status: StatusCode,
    headers: &HeaderMap,
    expected_size: u64,
) -> Result<u64, DownloadError> {
    match status {
        StatusCode::PARTIAL_CONTENT => {
            if file_answer::is_page(headers) {
                return Err(DownloadError::RelinkNotAFile);
            }
            let Some(actual) = parse_zero_byte_content_range(headers) else {
                return Err(DownloadError::RelinkSizeUnknown);
            };
            if actual != expected_size {
                return Err(DownloadError::RelinkSizeMismatch {
                    expected: expected_size,
                    actual,
                });
            }
            Ok(actual)
        }
        StatusCode::OK => {
            if file_answer::is_page(headers) {
                return Err(DownloadError::RelinkNotAFile);
            }
            if let Some(actual) = headers
                .get(CONTENT_LENGTH)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.trim().parse::<u64>().ok())
                .filter(|&size| size > 0)
                && actual != expected_size
            {
                return Err(DownloadError::RelinkSizeMismatch {
                    expected: expected_size,
                    actual,
                });
            }
            Err(DownloadError::RelinkRangeUnsupported)
        }
        StatusCode::RANGE_NOT_SATISFIABLE => Err(DownloadError::RelinkSizeMismatch {
            expected: expected_size,
            actual: 0,
        }),
        other => Err(DownloadError::RelinkHttpStatus {
            status: other.as_u16(),
        }),
    }
}

/// Probes the replacement URL (without holding queue locks) and returns a verified relink target if it supports
/// HTTP Range requests and matches `context.expected_size` exactly.
pub(super) fn probe(
    options: &RelinkOptions,
    context: &ProbeContext,
    cancel: &CancelToken,
) -> Result<VerifiedRelink, DownloadError> {
    let trimmed_url = options.url.trim();
    let Some(parsed_new_url) = look::web_address(trimmed_url) else {
        return Err(DownloadError::RelinkInvalidUrl);
    };
    let user_headers = parse_user_headers(options)?;
    let url = parsed_new_url.to_string();

    if let Some(host) = Host::of(&url)
        && !matches!(host, Host::Window(_))
    {
        return probe_file_host(host, &url, context, cancel);
    }
    probe_direct(parsed_new_url, url, user_headers, context)
}

fn probe_file_host(
    host: Host,
    url: &str,
    context: &ProbeContext,
    cancel: &CancelToken,
) -> Result<VerifiedRelink, DownloadError> {
    let client = hosts::client_for(host).map_err(|error| DownloadError::YtDlp { error })?;
    let share = host
        .read(&client, url, context.password.as_ref(), cancel)
        .map_err(|error| DownloadError::YtDlp { error })?;
    if share.files.len() != 1 {
        return Err(DownloadError::RelinkNotSingleFile);
    }
    let file = &share.files[0];
    if file.size > 0 && file.size != context.expected_size {
        return Err(DownloadError::RelinkSizeMismatch {
            expected: context.expected_size,
            actual: file.size,
        });
    }
    if file
        .source
        .countdown(&client, cancel)
        .map_err(|error| DownloadError::YtDlp { error })?
        .is_some()
    {
        return Err(DownloadError::RelinkRangeUnsupported);
    }
    let address = file
        .source
        .address(&client, cancel)
        .map_err(|error| DownloadError::YtDlp { error })?;
    let response = client
        .get(&address.url)
        .header(RANGE, "bytes=0-0")
        .header(ACCEPT_ENCODING, "identity")
        .send()
        .map_err(|error| DownloadError::YtDlp {
            error: hosts::network_error(error),
        })?;
    let response =
        hosts::checked(host.name(), response).map_err(|error| DownloadError::YtDlp { error })?;
    if let Some(error) = hosts::status_error(host, &response) {
        return Err(DownloadError::YtDlp { error });
    }
    let status = response.status();
    let verified_size = validate_range_response(status, response.headers(), context.expected_size)?;
    drop(response);
    let site = host_label(url);
    debug_log::write(
        Area::Downloads,
        format_args!(
            "relink probe {site} -> HTTP {} ({verified_size} bytes)",
            status.as_u16()
        ),
    );
    Ok(VerifiedRelink::FileHost {
        url: url.to_owned(),
        site: host.site().to_owned(),
        site_name: host.domains()[0].to_owned(),
        video_id: share.video_info().video_id,
        size: verified_size,
    })
}

fn probe_direct(
    parsed_new_url: reqwest::Url,
    url: String,
    user_headers: Vec<SentHeader>,
    context: &ProbeContext,
) -> Result<VerifiedRelink, DownloadError> {
    let same_origin = look::web_address(&context.old_url)
        .is_some_and(|old_url| look::keeps_credentials(&old_url, &parsed_new_url));
    let carried = if same_origin {
        context.existing_headers.as_slice()
    } else {
        &[]
    };
    let effective_headers = merge_headers(carried, &user_headers);
    let preserve_headers =
        !user_headers.is_empty() || (same_origin && context.existing_preserve_headers);
    let has_explicit_cookie = user_headers.iter().any(|header| {
        header.name.eq_ignore_ascii_case("cookie") && !header.value.trim().is_empty()
    });

    let mut request_headers = build_request_headers(&effective_headers, preserve_headers);
    if !has_explicit_cookie
        && let Some(cookie) = context.browser_cookies.as_ref().and_then(|source| {
            source.cookies_for(
                &url,
                same_origin
                    .then_some(context.old_store_id.as_deref())
                    .flatten(),
                None,
            )
        })
    {
        set_cookie_header(&mut request_headers, &cookie);
    }

    let client = look::client().map_err(|error| DownloadError::YtDlp {
        error: crate::metadata::PreviewError::Network {
            detail: error.to_string(),
        },
    })?;
    let mut outcome = send_range_probe(
        &client,
        parsed_new_url.clone(),
        request_headers.clone(),
        context.expected_size,
    )?;
    if !has_explicit_cookie
        && matches!(
            outcome,
            Err(DownloadError::RelinkHttpStatus { status: 401 | 403 })
                | Err(DownloadError::RelinkNotAFile)
        )
        && let Some(cookie) = browsers::firefox_cookie_header_for_source(
            &url,
            context.old_browser.as_deref(),
            context.effective_cookie_source.as_ref(),
        )
    {
        let mut retry_headers = request_headers;
        set_cookie_header(&mut retry_headers, &cookie);
        outcome = send_range_probe(
            &client,
            parsed_new_url,
            retry_headers,
            context.expected_size,
        )?;
    }

    let verified_size = outcome?;
    let site = host_label(&url);
    debug_log::write(
        Area::Downloads,
        format_args!("relink probe {site} -> verified ({verified_size} bytes)"),
    );
    Ok(VerifiedRelink::Direct {
        url,
        size: verified_size,
        headers: effective_headers,
        preserve_headers,
        same_origin,
    })
}

fn send_range_probe(
    client: &reqwest::blocking::Client,
    mut url: reqwest::Url,
    mut headers: HeaderMap,
    expected_size: u64,
) -> Result<Result<u64, DownloadError>, DownloadError> {
    headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    headers.insert(RANGE, HeaderValue::from_static("bytes=0-0"));
    for hop in 0..=look::REDIRECTS_AT_MOST {
        let response = client
            .get(url.clone())
            .headers(headers.clone())
            .send()
            .map_err(|error| DownloadError::YtDlp {
                error: crate::metadata::PreviewError::Network {
                    detail: error.to_string(),
                },
            })?;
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
                return Ok(Err(DownloadError::RelinkHttpStatus {
                    status: status.as_u16(),
                }));
            };
            if !look::keeps_credentials(&url, &next) {
                for name in &look::CREDENTIALS {
                    headers.remove(name);
                }
            }
            url = next;
            continue;
        }
        return Ok(validate_range_response(
            status,
            response.headers(),
            expected_size,
        ));
    }
    Ok(Err(DownloadError::RelinkHttpStatus { status: 310 }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosts::test_server::{Reply, TestServer};

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        pairs
            .iter()
            .map(|(name, value)| {
                (
                    HeaderName::from_static(name),
                    HeaderValue::from_static(value),
                )
            })
            .collect()
    }

    #[test]
    fn debug_redacts_secrets() {
        let options = RelinkOptions {
            url: "https://cdn.example.org/private/archive.zip?sig=secret".to_owned(),
            cookie: Some("session=super-secret-cookie".to_owned()),
            referer: Some("https://members.example.org/token=abc".to_owned()),
            extra_headers: Some("Authorization: Bearer top-secret-token".to_owned()),
        };
        let debug = format!("{options:?}");
        assert!(debug.contains("cdn.example.org"));
        assert!(!debug.contains("super-secret-cookie"));
        assert!(!debug.contains("top-secret-token"));
        assert!(!debug.contains("members.example.org"));
        assert!(!debug.contains("sig=secret"));
    }

    #[test]
    fn parses_and_validates_user_headers_without_leaking_values() {
        let valid = RelinkOptions {
            url: "https://cdn.example.org/file.bin".to_owned(),
            cookie: Some("a=1".to_owned()),
            referer: Some("https://cdn.example.org/".to_owned()),
            extra_headers: Some("\nX-Token: abc:def\nCookie: a=2\n".to_owned()),
        };
        let parsed = parse_user_headers(&valid).unwrap();
        assert_eq!(parsed.len(), 3);
        assert!(
            parsed
                .iter()
                .any(|h| h.name == "cookie" && h.value == "a=2")
        );
        assert!(
            parsed
                .iter()
                .any(|h| h.name == "referer" && h.value == "https://cdn.example.org/")
        );
        assert!(
            parsed
                .iter()
                .any(|h| h.name == "x-token" && h.value == "abc:def")
        );

        let bad_value = "Authorization: Bearer super-secret\nbad line secret-value";
        let err = parse_user_headers(&RelinkOptions {
            url: "https://cdn.example.org/file.bin".to_owned(),
            extra_headers: Some(bad_value.to_owned()),
            ..Default::default()
        })
        .unwrap_err();
        assert!(matches!(err, DownloadError::RelinkInvalidHeader { .. }));
        assert!(!err.to_string().contains("super-secret"));
        assert!(!err.to_string().contains("secret-value"));

        let reserved = parse_user_headers(&RelinkOptions {
            url: "https://cdn.example.org/file.bin".to_owned(),
            extra_headers: Some("Range: bytes=0-10".to_owned()),
            ..Default::default()
        })
        .unwrap_err();
        assert!(matches!(
            reserved,
            DownloadError::RelinkInvalidHeader { .. }
        ));

        let crlf = parse_user_headers(&RelinkOptions {
            url: "https://cdn.example.org/file.bin".to_owned(),
            cookie: Some("a=1\r\nX-Evil: 2".to_owned()),
            ..Default::default()
        })
        .unwrap_err();
        assert!(matches!(crlf, DownloadError::RelinkInvalidHeader { .. }));
    }

    #[test]
    fn parses_zero_byte_content_range_and_validates_responses() {
        assert_eq!(
            parse_zero_byte_content_range(&headers(&[("content-range", "bytes 0-0/1024")])),
            Some(1024)
        );
        assert_eq!(
            parse_zero_byte_content_range(&headers(&[("content-range", "BYTES 0-0/512")])),
            Some(512)
        );
        assert_eq!(
            parse_zero_byte_content_range(&headers(&[("content-range", "bytes 10-10/1024")])),
            None
        );
        assert_eq!(
            parse_zero_byte_content_range(&headers(&[("content-range", "bytes 0-0/*")])),
            None
        );

        assert_eq!(
            validate_range_response(
                StatusCode::PARTIAL_CONTENT,
                &headers(&[
                    ("content-range", "bytes 0-0/1024"),
                    ("content-type", "application/zip"),
                ]),
                1024,
            ),
            Ok(1024)
        );
        assert_eq!(
            validate_range_response(
                StatusCode::PARTIAL_CONTENT,
                &headers(&[("content-range", "bytes 0-0/2048")]),
                1024,
            ),
            Err(DownloadError::RelinkSizeMismatch {
                expected: 1024,
                actual: 2048,
            })
        );
        assert_eq!(
            validate_range_response(
                StatusCode::PARTIAL_CONTENT,
                &headers(&[
                    ("content-range", "bytes 0-0/1024"),
                    ("content-type", "text/html; charset=utf-8"),
                ]),
                1024,
            ),
            Err(DownloadError::RelinkNotAFile)
        );
        assert_eq!(
            validate_range_response(
                StatusCode::OK,
                &headers(&[("content-length", "1024")]),
                1024,
            ),
            Err(DownloadError::RelinkRangeUnsupported)
        );
        assert_eq!(
            validate_range_response(StatusCode::OK, &headers(&[("content-length", "999")]), 1024,),
            Err(DownloadError::RelinkSizeMismatch {
                expected: 1024,
                actual: 999,
            })
        );
        assert_eq!(
            validate_range_response(StatusCode::FORBIDDEN, &HeaderMap::new(), 1024),
            Err(DownloadError::RelinkHttpStatus { status: 403 })
        );
    }

    #[test]
    fn cross_origin_redirect_strips_credentials_during_probe() {
        let target = TestServer::start(move |request| {
            let cookie = request.header("cookie").unwrap_or_default().to_owned();
            let auth = request
                .header("authorization")
                .unwrap_or_default()
                .to_owned();
            assert!(cookie.is_empty(), "cookie leaked across origin: {cookie}");
            assert!(auth.is_empty(), "auth leaked across origin: {auth}");
            Reply::new(206, b"x".to_vec())
                .with("Content-Range", "bytes 0-0/100")
                .with("Content-Type", "application/octet-stream")
        });
        let target_url = target.url("/file.bin");
        let origin = TestServer::start(move |_| {
            Reply::new(302, Vec::new()).with("Location", target_url.clone())
        });
        let options = RelinkOptions {
            url: origin.url("/start"),
            cookie: Some("session=secret".to_owned()),
            extra_headers: Some("Authorization: Bearer secret".to_owned()),
            ..Default::default()
        };
        let context = ProbeContext {
            old_url: origin.url("/old"),
            old_browser: None,
            old_store_id: None,
            expected_size: 100,
            password: None,
            effective_cookie_source: None,
            existing_headers: Vec::new(),
            existing_preserve_headers: false,
            browser_cookies: None,
        };
        let verified = probe(&options, &context, &CancelToken::new()).unwrap();
        assert!(matches!(verified, VerifiedRelink::Direct { size: 100, .. }));
    }
}
