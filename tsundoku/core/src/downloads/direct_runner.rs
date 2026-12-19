//! Downloading a single direct HTTP(S) file without a tool (`browser` hand-over in Take mode, and direct file
//! links): streams an already-opened response when one was handed over from `browser::look::probe`, or requests the
//! file itself with `Range` resume, speed limiting, and browser-agnostic cookie resolution.
//!
//! Privacy: cookies and request headers stay in memory only and are never written to SQLite, settings, backups, or
//! logs. The download's log names only the host, byte counts, and status codes.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use reqwest::StatusCode;
use reqwest::blocking::{Client, Response};
use reqwest::header::{
    ACCEPT_ENCODING, AUTHORIZATION, COOKIE, HeaderMap, HeaderName, HeaderValue, LOCATION, RANGE,
};
use serde::{Deserialize, Serialize};

use super::file_answer::{self, NotTheFile};
use super::file_runner::{BUFFER_SIZE, Meter, bytes_per_second, destination_of, file_error, place};
use super::runner::{JobOutcome, JobSpec, make_folders, open_log, seconds_since_epoch, write_log};
use super::{DownloadError, DownloadProgress, DownloadStage};
use crate::browser::{SentHeader, look};
use crate::browsers;
use crate::cancel::CancelToken;
use crate::metadata::PreviewError;
use crate::sync::lock;

/// Persisted metadata for a direct HTTP file download (`queue_items.direct`). Contains NO cookies, NO `Authorization`
/// headers, and NO other request headers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectFile {
    pub download_url: String,
    pub file_name: String,
    pub expected_size: Option<u64>,
    pub browser: Option<String>,
    pub store_id: Option<String>,
}

/// Asks a connected browser extension for fresh cookies for `url` (scoped to `store_id` when given). Returns
/// `Some(cookie_header)` when a browser answered (`""` when the site has none), or `None` when no browser is
/// connected or the request timed out / was refused.
pub trait BrowserCookies: Send + Sync {
    fn cookies_for(&self, url: &str, store_id: Option<&str>) -> Option<String>;
}

/// A live HTTP `Response` already opened by `browser::look::probe` (and verified strictly the file), held once so an
/// immediately-starting download streams from byte 0 without a second GET.
pub struct OpenedStream(Mutex<Option<Response>>);

impl OpenedStream {
    pub fn new(response: Response) -> Self {
        Self(Mutex::new(Some(response)))
    }

    pub fn take(&self) -> Option<Response> {
        lock(&self.0).take()
    }
}

impl fmt::Debug for OpenedStream {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("OpenedStream")
    }
}

/// In-memory-only runtime state kept by `DownloadQueue` for a direct browser download (never persisted).
pub(super) struct DirectRuntime {
    pub headers: Vec<SentHeader>,
    pub opened: Option<Arc<OpenedStream>>,
    pub opened_total: Option<u64>,
    /// When `true`, `headers` includes user-supplied headers from Relink and keeps all non-hop-by-hop headers.
    pub preserve_headers: bool,
}

/// What a direct HTTP run needs beyond `JobSpec`'s own fields.
#[derive(Clone)]
pub struct DirectJob {
    pub file: DirectFile,
    /// In-memory request headers handed over by the browser or supplied by Relink (never persisted).
    pub headers: Vec<SentHeader>,
    /// When `true`, keep custom non-hop-by-hop headers from `headers` instead of limiting to `look::replayed`.
    pub preserve_headers: bool,
    /// Live response opened during the browser probe, when the download started right away from byte 0.
    pub opened: Option<Arc<OpenedStream>>,
    pub opened_total: Option<u64>,
    /// Live bridge to ask the connected browser extension for fresh cookies on resume / retry.
    pub browser_cookies: Option<Arc<dyn BrowserCookies>>,
}

impl fmt::Debug for DirectJob {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DirectJob")
            .field("file", &self.file)
            .field("has_headers", &!self.headers.is_empty())
            .field("has_opened", &self.opened.is_some())
            .finish_non_exhaustive()
    }
}

enum Stop {
    Cancelled,
    NeedsBrowser(Option<String>),
    Failed(DownloadError),
}

impl From<DownloadError> for Stop {
    fn from(error: DownloadError) -> Self {
        Self::Failed(error)
    }
}

impl From<PreviewError> for Stop {
    fn from(error: PreviewError) -> Self {
        match error {
            PreviewError::Cancelled => Self::Cancelled,
            error => Self::Failed(DownloadError::YtDlp { error }),
        }
    }
}

impl From<super::file_runner::Cancelled> for Stop {
    fn from(_: super::file_runner::Cancelled) -> Self {
        Self::Cancelled
    }
}

pub(super) fn run(
    job: &JobSpec,
    direct: &DirectJob,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(DownloadProgress),
) -> JobOutcome {
    let mut log = open_log(&job.log_path);
    match download(job, direct, cancel, &mut log, on_progress) {
        Ok(saved) => JobOutcome::Finished {
            files: vec![saved],
            format: None,
            shared: Vec::new(),
        },
        Err(Stop::Cancelled) => JobOutcome::Cancelled,
        Err(Stop::NeedsBrowser(browser)) => {
            write_log(
                &mut log,
                &format!(
                    "waiting for {} to open so cookies can be read",
                    browser.as_deref().unwrap_or("the browser")
                ),
            );
            JobOutcome::NeedsBrowser(browser)
        }
        Err(Stop::Failed(error)) => {
            write_log(&mut log, &format!("failed: {error}"));
            JobOutcome::Failed(error)
        }
    }
}

fn download(
    job: &JobSpec,
    direct: &DirectJob,
    cancel: &CancelToken,
    log: &mut Option<File>,
    on_progress: &mut dyn FnMut(DownloadProgress),
) -> Result<std::path::PathBuf, Stop> {
    make_folders(job)?;
    let site = host_label(&direct.file.download_url);
    write_log(
        log,
        &format!("=== {} direct download from {site}", seconds_since_epoch()),
    );
    on_progress(DownloadProgress::at(DownloadStage::Starting));

    let destination = destination_of(
        &job.folder,
        Path::new(&direct.file.file_name),
        job.shared_file_name.as_deref(),
    );
    let part = super::runner::part_path(&job.temp_folder, "0");
    super::runner::migrate_legacy_part(&job.temp_folder.join("0.part"), &part);
    let mut offset = fs::metadata(&part).map_or(0, |metadata| metadata.len());
    let expected = direct.file.expected_size;
    if let Some(total) = expected {
        if offset > total {
            offset = 0;
        } else if offset == total && offset > 0 {
            on_progress(DownloadProgress::at(DownloadStage::Finishing));
            return Ok(place(&part, &destination)?);
        }
    }

    let rate = job.rate_limit.as_deref().and_then(bytes_per_second);
    let mut meter = Meter::new(expected.unwrap_or(0), rate);

    let (mut response, expected_total) = if offset == 0
        && let Some(opened) = direct.opened.as_ref().and_then(|stream| stream.take())
    {
        write_log(log, "streaming handed-over response");
        (opened, direct.opened_total.or(expected))
    } else {
        open_response(job, direct, &site, &mut offset, cancel, log)?
    };

    if let Some(total) = expected_total
        && expected != Some(total)
    {
        meter.grow(total.saturating_sub(expected.unwrap_or(0)));
    }
    meter.skip(offset);
    meter.start_transfer();

    let mut output = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&part)
        .map_err(|error| file_error(&part, &error))?;
    output
        .set_len(offset)
        .map_err(|error| file_error(&part, &error))?;
    output
        .seek(SeekFrom::Start(offset))
        .map_err(|error| file_error(&part, &error))?;

    let mut buffer = vec![0; BUFFER_SIZE];
    loop {
        if cancel.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        let count = response
            .read(&mut buffer)
            .map_err(|error| PreviewError::Network {
                detail: error.to_string(),
            })?;
        if count == 0 {
            break;
        }
        output
            .write_all(&buffer[..count])
            .map_err(|error| file_error(&part, &error))?;
        offset += count as u64;
        meter.add(count as u64, cancel, on_progress)?;
    }
    output.flush().map_err(|error| file_error(&part, &error))?;

    if let Some(total) = expected_total
        && offset != total
    {
        return Err(PreviewError::Network {
            detail: format!("{site} stopped sending after {offset} of {total} bytes"),
        }
        .into());
    }

    on_progress(DownloadProgress::at(DownloadStage::Finishing));
    Ok(place(&part, &destination)?)
}

fn open_response(
    job: &JobSpec,
    direct: &DirectJob,
    site: &str,
    offset: &mut u64,
    cancel: &CancelToken,
    log: &mut Option<File>,
) -> Result<(Response, Option<u64>), Stop> {
    let client = look::client().map_err(|error| PreviewError::Network {
        detail: error.to_string(),
    })?;

    // Tier 1: ask the connected extension for fresh cookies unless Relink supplied an explicit Cookie header.
    let has_explicit_cookie = direct.preserve_headers
        && direct.headers.iter().any(|header| {
            header.name.eq_ignore_ascii_case("cookie") && !header.value.trim().is_empty()
        });
    if !has_explicit_cookie
        && let Some(cookie_header) = direct.browser_cookies.as_ref().and_then(|source| {
            source.cookies_for(&direct.file.download_url, direct.file.store_id.as_deref())
        })
    {
        let mut headers = build_request_headers(&direct.headers, direct.preserve_headers);
        set_cookie_header(&mut headers, &cookie_header);
        return send_and_validate(
            &client,
            job,
            &direct.file,
            site,
            headers,
            offset,
            cancel,
            log,
        );
    }

    // Tier 2: browser closed mid-session or explicit Relink headers supplied in memory.
    if !direct.headers.is_empty() {
        let headers = build_request_headers(&direct.headers, direct.preserve_headers);
        return send_and_validate(
            &client,
            job,
            &direct.file,
            site,
            headers,
            offset,
            cancel,
            log,
        );
    }

    // Tier 3: after Tsundoku restart with browser closed. Try cookie-less first; if refused for auth/page,
    // read Firefox-family profile DB if available, otherwise ask the user to open the browser.
    let mut headers = HeaderMap::new();
    headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    match send_once(&client, &direct.file, headers, *offset, cancel)? {
        Ok((response, total, effective_offset)) => {
            *offset = effective_offset;
            write_offset(log, *offset);
            Ok((response, Some(total)))
        }
        Err(not) if needs_auth_cookies(&not) => {
            let effective_source = job
                .cookie_source
                .clone()
                .or_else(|| job.rule_cookies.clone());
            if let Some(cookie_header) = browsers::firefox_cookie_header_for_source(
                &direct.file.download_url,
                direct.file.browser.as_deref(),
                effective_source.as_ref(),
            ) {
                let mut retry_headers = HeaderMap::new();
                retry_headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
                set_cookie_header(&mut retry_headers, &cookie_header);
                return send_and_validate(
                    &client,
                    job,
                    &direct.file,
                    site,
                    retry_headers,
                    offset,
                    cancel,
                    log,
                );
            }
            Err(Stop::NeedsBrowser(direct.file.browser.clone()))
        }
        Err(_) => Err(Stop::Failed(DownloadError::DirectLinkExpired {
            site: site.to_owned(),
            page: job.url.clone(),
        })),
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "single direct HTTP fetch attempt with headers, offset, and log"
)]
fn send_and_validate(
    client: &Client,
    job: &JobSpec,
    file: &DirectFile,
    site: &str,
    headers: HeaderMap,
    offset: &mut u64,
    cancel: &CancelToken,
    log: &mut Option<File>,
) -> Result<(Response, Option<u64>), Stop> {
    match send_once(client, file, headers, *offset, cancel)? {
        Ok((response, total, effective_offset)) => {
            *offset = effective_offset;
            write_offset(log, *offset);
            Ok((response, Some(total)))
        }
        Err(not) => {
            write_log(log, &format!("{site} refused direct request: {not:?}"));
            Err(Stop::Failed(DownloadError::DirectLinkExpired {
                site: site.to_owned(),
                page: job.url.clone(),
            }))
        }
    }
}

fn send_once(
    client: &Client,
    file: &DirectFile,
    mut headers: HeaderMap,
    offset: u64,
    cancel: &CancelToken,
) -> Result<Result<(Response, u64, u64), NotTheFile>, Stop> {
    if offset > 0
        && let Ok(range) = HeaderValue::from_str(&format!("bytes={offset}-"))
    {
        headers.insert(RANGE, range);
    }
    let Some(mut url) = look::web_address(&file.download_url) else {
        return Ok(Err(NotTheFile::Status(400)));
    };
    for hop in 0..=look::REDIRECTS_AT_MOST {
        if cancel.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        let response = client
            .get(url.clone())
            .headers(headers.clone())
            .send()
            .map_err(|error| PreviewError::Network {
                detail: error.to_string(),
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
                return Ok(Err(NotTheFile::Status(status.as_u16())));
            };
            if !look::keeps_credentials(&url, &next) {
                for name in &look::CREDENTIALS {
                    headers.remove(name);
                }
            }
            url = next;
            continue;
        }
        let effective_offset = if offset > 0 && status == StatusCode::OK {
            0
        } else {
            offset
        };
        return match file_answer::strictly_the_file(
            status,
            response.headers(),
            effective_offset,
            file.expected_size,
        ) {
            Ok(total) => Ok(Ok((response, total, effective_offset))),
            Err(not) => Ok(Err(not)),
        };
    }
    Ok(Err(NotTheFile::Status(310)))
}

/// Hop-by-hop and request-framing headers that must not be copied verbatim from user input.
pub(crate) const FORBIDDEN_HEADER_NAMES: &[&str] = &[
    "host",
    "connection",
    "content-length",
    "transfer-encoding",
    "range",
    "accept-encoding",
    "te",
    "trailer",
    "upgrade",
    "keep-alive",
    "proxy-connection",
];

/// Builds a `HeaderMap` for direct HTTP requests. When `preserve_all` is `false`, delegates to `look::replayed`;
/// when `true` (Relink), preserves all valid non-hop-by-hop headers and marks credentials sensitive.
pub(crate) fn build_request_headers(headers: &[SentHeader], preserve_all: bool) -> HeaderMap {
    if !preserve_all {
        return look::replayed(headers);
    }
    let mut map = HeaderMap::new();
    map.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    for header in headers {
        let lower = header.name.trim().to_ascii_lowercase();
        if FORBIDDEN_HEADER_NAMES.contains(&lower.as_str()) {
            continue;
        }
        let Ok(name) = HeaderName::from_bytes(lower.as_bytes()) else {
            continue;
        };
        let Ok(mut value) = HeaderValue::from_str(header.value.trim()) else {
            continue;
        };
        if name == COOKIE || name == AUTHORIZATION {
            value.set_sensitive(true);
        }
        map.insert(name, value);
    }
    map
}

pub(crate) fn set_cookie_header(headers: &mut HeaderMap, cookie_header: &str) {
    if cookie_header.is_empty() {
        headers.remove(COOKIE);
    } else if let Ok(mut value) = HeaderValue::from_str(cookie_header) {
        value.set_sensitive(true);
        headers.insert(COOKIE, value);
    }
}

fn needs_auth_cookies(not: &NotTheFile) -> bool {
    matches!(not, NotTheFile::Status(401 | 403) | NotTheFile::Page)
}

fn write_offset(log: &mut Option<File>, offset: u64) {
    if offset > 0 {
        write_log(log, &format!("continuing at {offset} bytes"));
    }
}

pub(crate) fn host_label(url: &str) -> String {
    crate::browser::host_of(url).unwrap_or_else(|| "site".to_owned())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::browser::offer::{Offer, OfferVia};
    use crate::hosts::test_server::{Reply, TestServer};

    fn test_job(folder: &Path, page: &str) -> JobSpec {
        JobSpec {
            id: 42,
            url: page.to_owned(),
            preset: None,
            folder: folder.join("out"),
            temp_folder: folder.join("out").join(".tsundoku-42"),
            log_path: folder.join("42.log"),
            overwrite: false,
            yt_dlp: None,
            ffmpeg: None,
            deno: None,
            caches: None,
            rate_limit: None,
            cookies: None,
            post: None,
            files: None,
            files_pause: None,
            picked_files: None,
            shared_file_name: None,
            custom_name: None,
            caught_links: Vec::new(),
            window_offer: None,
            direct: None,
            unpack: None,
            unpack_only: None,
            password: None,
            stream_headers: Vec::new(),
            stream_store_id: None,
            stream_referer: None,
            stream_title: None,
            browser_cookies: None,
            cookie_source: None,
            rule_cookies: None,
            clip_range: None,
            exact_cut: false,
        }
    }

    fn test_file(
        url: &str,
        name: &str,
        expected_size: Option<u64>,
        browser: Option<&str>,
    ) -> DirectFile {
        DirectFile {
            download_url: url.to_owned(),
            file_name: name.to_owned(),
            expected_size,
            browser: browser.map(str::to_owned),
            store_id: None,
        }
    }

    struct StubCookies(Option<String>);

    impl BrowserCookies for StubCookies {
        fn cookies_for(&self, _url: &str, _store_id: Option<&str>) -> Option<String> {
            self.0.clone()
        }
    }

    #[test]
    fn streams_opened_response_from_probe_without_second_request() {
        let hits = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&hits);
        let payload = vec![9u8; 4096];
        let body = payload.clone();
        let server = TestServer::start(move |_| {
            seen.fetch_add(1, Ordering::SeqCst);
            Reply::new(200, body.clone()).with("Content-Type", "application/zip")
        });
        let url = server.url("/pack.zip?token=secret-token");
        let offer = Offer {
            id: "o1".to_owned(),
            via: OfferVia::Headers,
            url: url.clone(),
            first_url: Some(url.clone()),
            page: Some("https://example.com/post".to_owned()),
            name: "pack.zip".to_owned(),
            size: Some(4096),
            kind: "application/zip".to_owned(),
            why: "attachment".to_owned(),
            frame: Some("main_frame".to_owned()),
            store_id: None,
            path: None,
            download_id: None,
            skip_duplicate: false,
            headers: vec![SentHeader {
                name: "Cookie".to_owned(),
                value: "session=secret-cookie".to_owned(),
            }],
        };
        let client = look::client().unwrap();
        let (look, opened) = look::probe(&client, &offer, true);
        assert_eq!(look.answer, look::LookAnswer::File { size: 4096 });
        let opened = opened.expect("probe keeps streaming response");

        let folder = tempfile::tempdir().unwrap();
        let job = test_job(folder.path(), "https://example.com/post");
        let direct = DirectJob {
            file: test_file(&url, "pack.zip", Some(4096), Some("Zen")),
            headers: offer.headers,
            preserve_headers: false,
            opened: Some(Arc::new(OpenedStream::new(opened))),
            opened_total: Some(4096),
            browser_cookies: None,
        };
        let outcome = run(&job, &direct, &CancelToken::new(), &mut |_| {});
        let JobOutcome::Finished { files, .. } = outcome else {
            panic!("expected Finished, got {outcome:?}");
        };
        assert_eq!(hits.load(Ordering::SeqCst), 1, "only one GET sent");
        assert_eq!(fs::read(&files[0]).unwrap(), payload);
        let log = fs::read_to_string(&job.log_path).unwrap();
        assert!(!log.contains("secret-cookie"), "{log}");
        assert!(!log.contains("secret-token"), "{log}");
    }

    #[test]
    fn resumes_from_partial_file_using_fresh_extension_cookies() {
        let payload = (0..1024u32).map(|i| (i % 251) as u8).collect::<Vec<u8>>();
        let body = payload.clone();
        let server = TestServer::start(move |request| {
            if request.header("cookie") != Some("auth=fresh") {
                return Reply::new(403, "Forbidden").with("Content-Type", "text/html");
            }
            if let Some(range) = request.header("range")
                && let Some(start) = range
                    .strip_prefix("bytes=")
                    .and_then(|rest| rest.strip_suffix('-'))
                    .and_then(|num| num.parse::<usize>().ok())
            {
                let slice = body[start..].to_vec();
                return Reply::new(206, slice)
                    .with("Content-Type", "application/octet-stream")
                    .with(
                        "Content-Range",
                        format!("bytes {start}-{}/{}", body.len() - 1, body.len()),
                    );
            }
            Reply::new(200, body.clone()).with("Content-Type", "application/octet-stream")
        });

        let folder = tempfile::tempdir().unwrap();
        let job = test_job(folder.path(), "https://example.com/dl");
        fs::create_dir_all(&job.temp_folder).unwrap();
        fs::write(job.temp_folder.join("0.part"), &payload[..400]).unwrap();

        let direct = DirectJob {
            file: test_file(
                &server.url("/file.bin"),
                "file.bin",
                Some(1024),
                Some("Zen"),
            ),
            headers: vec![SentHeader {
                name: "Cookie".to_owned(),
                value: "auth=stale".to_owned(),
            }],
            preserve_headers: false,
            opened: None,
            opened_total: None,
            browser_cookies: Some(Arc::new(StubCookies(Some("auth=fresh".to_owned())))),
        };
        let outcome = run(&job, &direct, &CancelToken::new(), &mut |_| {});
        let JobOutcome::Finished { files, .. } = outcome else {
            panic!("expected Finished, got {outcome:?}");
        };
        assert_eq!(fs::read(&files[0]).unwrap(), payload);
    }

    #[test]
    fn falls_back_to_in_memory_headers_then_needs_browser_after_restart() {
        let server = TestServer::start(|request| {
            if request.header("cookie") == Some("s=1") {
                Reply::new(200, b"hello".to_vec()).with("Content-Type", "application/octet-stream")
            } else {
                Reply::new(403, "Sign in").with("Content-Type", "text/html")
            }
        });
        let folder = tempfile::tempdir().unwrap();
        let url = server.url("/secret.bin");

        // Tier 2: browser closed mid-session, in-memory headers still succeed.
        let job = test_job(folder.path(), "https://example.com/page");
        let tier2 = DirectJob {
            file: test_file(&url, "secret.bin", Some(5), Some("Chrome")),
            headers: vec![SentHeader {
                name: "Cookie".to_owned(),
                value: "s=1".to_owned(),
            }],
            preserve_headers: false,
            opened: None,
            opened_total: None,
            browser_cookies: Some(Arc::new(StubCookies(None))),
        };
        assert!(matches!(
            run(&job, &tier2, &CancelToken::new(), &mut |_| {}),
            JobOutcome::Finished { .. }
        ));

        // Tier 3: after restart (no headers in memory, Chromium browser closed) -> NeedsBrowser("Chrome").
        let tier3 = DirectJob {
            file: test_file(&url, "secret.bin", Some(5), Some("Chrome")),
            headers: Vec::new(),
            preserve_headers: false,
            opened: None,
            opened_total: None,
            browser_cookies: None,
        };
        assert_eq!(
            run(&job, &tier3, &CancelToken::new(), &mut |_| {}),
            JobOutcome::NeedsBrowser(Some("Chrome".to_owned()))
        );
    }

    #[test]
    fn expired_or_one_time_link_fails_with_direct_link_expired() {
        let server = TestServer::start(|_| Reply::new(410, "Gone"));
        let folder = tempfile::tempdir().unwrap();
        let job = test_job(folder.path(), "https://example.com/source");
        let direct = DirectJob {
            file: test_file(&server.url("/gone.zip"), "gone.zip", Some(100), Some("Zen")),
            headers: Vec::new(),
            preserve_headers: false,
            opened: None,
            opened_total: None,
            browser_cookies: None,
        };
        assert_eq!(
            run(&job, &direct, &CancelToken::new(), &mut |_| {}),
            JobOutcome::Failed(DownloadError::DirectLinkExpired {
                site: "127.0.0.1".to_owned(),
                page: "https://example.com/source".to_owned(),
            })
        );
    }

    #[test]
    fn interrupted_direct_download_keeps_tsundoku_part_and_resumes_cleanly() {
        use std::io::{BufRead, BufReader};
        use std::net::TcpListener;

        let payload = (0..2048u32).map(|i| (i % 251) as u8).collect::<Vec<u8>>();
        let server_payload = payload.clone();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for (attempt, stream) in listener.incoming().take(2).flatten().enumerate() {
                let mut reader = BufReader::new(&stream);
                let mut request_line = String::new();
                let _ = reader.read_line(&mut request_line);
                let mut range_start = None;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
                        break;
                    }
                    if let Some(rest) = line
                        .to_ascii_lowercase()
                        .strip_prefix("range:")
                        .map(str::trim)
                        && let Some(start) = rest
                            .strip_prefix("bytes=")
                            .and_then(|value| value.strip_suffix('-'))
                            .and_then(|num| num.parse::<usize>().ok())
                    {
                        range_start = Some(start);
                    }
                }
                let mut out = &stream;
                if attempt == 0 {
                    // Advertise full Content-Length (2048) then close after 600 bytes to simulate an interrupted run.
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
                        server_payload.len()
                    );
                    let _ = out.write_all(head.as_bytes());
                    let _ = out.write_all(&server_payload[..600]);
                } else {
                    let start = range_start.unwrap_or(0);
                    let slice = &server_payload[start..];
                    let head = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
                        slice.len(),
                        start,
                        server_payload.len() - 1,
                        server_payload.len()
                    );
                    let _ = out.write_all(head.as_bytes());
                    let _ = out.write_all(slice);
                }
                let _ = out.flush();
            }
        });

        let folder = tempfile::tempdir().unwrap();
        let job = test_job(folder.path(), "https://example.com/page");
        let direct = DirectJob {
            file: test_file(
                &format!("http://{addr}/archive.zip"),
                "archive.zip",
                Some(2048),
                None,
            ),
            headers: Vec::new(),
            preserve_headers: false,
            opened: None,
            opened_total: None,
            browser_cookies: None,
        };

        let failed = run(&job, &direct, &CancelToken::new(), &mut |_| {});
        assert!(matches!(failed, JobOutcome::Failed(_)));
        assert!(!job.folder.join("archive.zip").exists());
        assert_eq!(
            fs::read(job.temp_folder.join("0.tsundoku.part")).unwrap(),
            &payload[..600]
        );
        assert!(!job.temp_folder.join("0.part").exists());

        let finished = run(&job, &direct, &CancelToken::new(), &mut |_| {});
        let JobOutcome::Finished { files, .. } = finished else {
            panic!("expected Finished after resume, got {finished:?}");
        };
        assert_eq!(files, vec![job.folder.join("archive.zip")]);
        assert_eq!(fs::read(&files[0]).unwrap(), payload);
        assert!(!job.temp_folder.join("0.tsundoku.part").exists());
    }
}
