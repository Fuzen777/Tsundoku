//! Bounded in-memory token registry and HTTP proxy for remote clip-trimmer previews (`TSUN-153`).
//!
//! Only opaque tokens minted from parsed yt-dlp metadata (`s-*` progressive/video-only streams, `sb-*` storyboard
//! sprite fragments) can be fetched through the `clippreview://` protocol — arbitrary URLs are never proxied.

use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use reqwest::header::{
    CONTENT_RANGE, CONTENT_TYPE, COOKIE, HeaderMap, HeaderName, HeaderValue, RANGE,
};

use crate::hosts;
use crate::sync::lock;

const MAX_STREAM_TOKENS: usize = 256;
const MAX_STORYBOARD_TOKENS: usize = 2048;
const MAX_STORYBOARD_CACHE_ENTRIES: usize = 64;

/// Default open-ended range chunk served to Chromium `<video>` elements (2 MiB).
pub const DEFAULT_STREAM_CHUNK_BYTES: u64 = 2 * 1024 * 1024;
/// Maximum range chunk bytes returned per `GET` request (4 MiB).
pub const MAX_STREAM_CHUNK_BYTES: u64 = 4 * 1024 * 1024;
/// Maximum body size allowed if an upstream ignores `Range` and answers `200 OK` (16 MiB).
const MAX_FULL_STREAM_BYTES: u64 = 16 * 1024 * 1024;
/// Maximum size of a single storyboard sprite sheet image (10 MiB).
const MAX_STORYBOARD_BYTES: u64 = 10 * 1024 * 1024;

const STRIPPED_HEADERS: [&str; 9] = [
    "host",
    "range",
    "connection",
    "accept-encoding",
    "content-length",
    "transfer-encoding",
    "te",
    "upgrade",
    "proxy-connection",
];

static NEXT_TOKEN_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone)]
struct StreamEntry {
    url: String,
    headers: Vec<(String, String)>,
    mime: String,
}

#[derive(Clone)]
struct StoryboardEntry {
    url: String,
    headers: Vec<(String, String)>,
}

#[derive(Clone)]
struct CachedImage {
    content_type: String,
    bytes: Vec<u8>,
}

#[derive(Default)]
struct Registry {
    stream_order: VecDeque<String>,
    streams: HashMap<String, StreamEntry>,
    storyboard_order: VecDeque<String>,
    storyboards: HashMap<String, StoryboardEntry>,
    cache_order: VecDeque<String>,
    storyboard_cache: HashMap<String, CachedImage>,
}

fn registry() -> &'static Mutex<Registry> {
    static REGISTRY: OnceLock<Mutex<Registry>> = OnceLock::new();
    REGISTRY.get_or_init(Mutex::default)
}

/// Response returned to the `clippreview://` URI scheme handler.
#[derive(Debug, Clone)]
pub struct ProxyResponse {
    pub status: u16,
    pub content_type: String,
    pub content_range: Option<String>,
    pub accept_ranges: bool,
    pub cache_control: &'static str,
    pub body: Vec<u8>,
}

impl ProxyResponse {
    fn status_only(status: u16, cache_control: &'static str) -> Self {
        Self {
            status,
            content_type: "text/plain; charset=utf-8".to_owned(),
            content_range: None,
            accept_ranges: false,
            cache_control,
            body: Vec::new(),
        }
    }
}

fn is_http_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.starts_with("https://") || trimmed.starts_with("http://")
}

/// Mints an opaque `s-<seq>` token for a remote HTTP(S) preview video stream.
pub fn register_stream(url: &str, headers: Vec<(String, String)>, mime: &str) -> Option<String> {
    let trimmed = url.trim();
    if !is_http_url(trimmed) {
        return None;
    }
    let token = format!("s-{}", NEXT_TOKEN_ID.fetch_add(1, Ordering::Relaxed));
    let mut guard = lock(registry());
    if guard.stream_order.len() >= MAX_STREAM_TOKENS
        && let Some(evicted) = guard.stream_order.pop_front()
    {
        guard.streams.remove(&evicted);
    }
    guard.stream_order.push_back(token.clone());
    guard.streams.insert(
        token.clone(),
        StreamEntry {
            url: trimmed.to_owned(),
            headers,
            mime: mime.to_owned(),
        },
    );
    Some(token)
}

/// Mints an opaque `sb-<seq>` token for a remote HTTP(S) storyboard sprite sheet image.
pub fn register_storyboard(url: &str, headers: Vec<(String, String)>) -> Option<String> {
    let trimmed = url.trim();
    if !is_http_url(trimmed) {
        return None;
    }
    let token = format!("sb-{}", NEXT_TOKEN_ID.fetch_add(1, Ordering::Relaxed));
    let mut guard = lock(registry());
    if guard.storyboard_order.len() >= MAX_STORYBOARD_TOKENS
        && let Some(evicted) = guard.storyboard_order.pop_front()
    {
        guard.storyboards.remove(&evicted);
        guard.storyboard_cache.remove(&evicted);
        guard.cache_order.retain(|id| id != &evicted);
    }
    guard.storyboard_order.push_back(token.clone());
    guard.storyboards.insert(
        token.clone(),
        StoryboardEntry {
            url: trimmed.to_owned(),
            headers,
        },
    );
    Some(token)
}

/// Merges video-level and format-level HTTP headers (case-insensitive override), strips hop-by-hop headers, and
/// attaches `Cookie` from `format_cookies.or(info_cookies)` when no `Cookie` header is already present.
pub fn merge_headers(
    info_headers: &HashMap<String, String>,
    format_headers: &HashMap<String, String>,
    info_cookies: Option<&str>,
    format_cookies: Option<&str>,
) -> Vec<(String, String)> {
    let mut ordered: Vec<(String, String)> = Vec::new();
    let mut index_by_lower: HashMap<String, usize> = HashMap::new();

    let mut insert = |raw_key: &str, raw_value: &str| {
        let key = raw_key.trim();
        let value = raw_value.trim();
        if key.is_empty() || value.is_empty() {
            return;
        }
        let lower = key.to_ascii_lowercase();
        if STRIPPED_HEADERS.contains(&lower.as_str()) {
            return;
        }
        if let Some(&existing) = index_by_lower.get(&lower) {
            ordered[existing] = (key.to_owned(), value.to_owned());
        } else {
            index_by_lower.insert(lower, ordered.len());
            ordered.push((key.to_owned(), value.to_owned()));
        }
    };

    for (key, value) in info_headers {
        insert(key, value);
    }
    for (key, value) in format_headers {
        insert(key, value);
    }

    if !index_by_lower.contains_key("cookie")
        && let Some(cookie_value) = format_cookies
            .or(info_cookies)
            .map(str::trim)
            .filter(|v| !v.is_empty())
    {
        ordered.push(("Cookie".to_owned(), cookie_value.to_owned()));
    }

    ordered
}

/// Rewrites an incoming HTTP `Range` header into a bounded chunk request so `<video>` seeks stay memory-safe.
pub fn bound_range_header(incoming: Option<&str>) -> String {
    let default_header = || format!("bytes=0-{}", DEFAULT_STREAM_CHUNK_BYTES.saturating_sub(1));
    let Some(spec) = incoming
        .map(str::trim)
        .and_then(|value| value.strip_prefix("bytes="))
    else {
        return default_header();
    };
    let Some(first) = spec.split(',').next().map(str::trim) else {
        return default_header();
    };
    let Some((left, right)) = first.split_once('-') else {
        return default_header();
    };
    let left = left.trim();
    let right = right.trim();
    if left.is_empty() {
        let Ok(suffix) = right.parse::<u64>() else {
            return default_header();
        };
        if suffix == 0 {
            return default_header();
        }
        return format!("bytes=-{}", suffix.min(MAX_STREAM_CHUNK_BYTES));
    }
    let Ok(start) = left.parse::<u64>() else {
        return default_header();
    };
    if right.is_empty() {
        let end = start.saturating_add(DEFAULT_STREAM_CHUNK_BYTES.saturating_sub(1));
        return format!("bytes={start}-{end}");
    }
    let Ok(requested_end) = right.parse::<u64>() else {
        return default_header();
    };
    if requested_end < start {
        return default_header();
    }
    let capped_end =
        requested_end.min(start.saturating_add(MAX_STREAM_CHUNK_BYTES.saturating_sub(1)));
    format!("bytes={start}-{capped_end}")
}

fn build_header_map(headers: &[(String, String)]) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (key, value) in headers {
        if let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(key.as_bytes()),
            HeaderValue::from_str(value),
        ) {
            if name == COOKIE {
                map.insert(COOKIE, val);
            } else {
                map.insert(name, val);
            }
        }
    }
    map
}

fn infer_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("image/png")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Fetches a registered `s-*` stream chunk or `sb-*` storyboard image using its stored request headers.
pub fn fetch_asset(token: &str, is_head: bool, incoming_range: Option<&str>) -> ProxyResponse {
    if token.starts_with("s-") {
        let entry = lock(registry()).streams.get(token).cloned();
        let Some(entry) = entry else {
            return ProxyResponse::status_only(404, "no-store");
        };
        return fetch_stream(&entry, is_head, incoming_range);
    }
    if token.starts_with("sb-") {
        let (entry, cached) = {
            let guard = lock(registry());
            (
                guard.storyboards.get(token).cloned(),
                guard.storyboard_cache.get(token).cloned(),
            )
        };
        let Some(entry) = entry else {
            return ProxyResponse::status_only(404, "no-store");
        };
        if let Some(image) = cached {
            return ProxyResponse {
                status: 200,
                content_type: image.content_type,
                content_range: None,
                accept_ranges: false,
                cache_control: "max-age=3600",
                body: if is_head { Vec::new() } else { image.bytes },
            };
        }
        return fetch_storyboard(token, &entry, is_head);
    }
    ProxyResponse::status_only(404, "no-store")
}

fn fetch_stream(entry: &StreamEntry, is_head: bool, incoming_range: Option<&str>) -> ProxyResponse {
    let Ok(client) = hosts::client() else {
        return ProxyResponse::status_only(502, "no-store");
    };
    let headers = build_header_map(&entry.headers);
    if is_head {
        let Ok(response) = client.head(&entry.url).headers(headers).send() else {
            return ProxyResponse::status_only(502, "no-store");
        };
        let status = response.status().as_u16();
        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .filter(|v| !v.is_empty())
            .unwrap_or(&entry.mime)
            .to_owned();
        let content_range = response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        return ProxyResponse {
            status,
            content_type,
            content_range,
            accept_ranges: true,
            cache_control: "no-store",
            body: Vec::new(),
        };
    }

    let range_header = bound_range_header(incoming_range);
    let Ok(response) = client
        .get(&entry.url)
        .headers(headers)
        .header(RANGE, range_header)
        .send()
    else {
        return ProxyResponse::status_only(502, "no-store");
    };
    let status = response.status().as_u16();
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.is_empty())
        .unwrap_or(&entry.mime)
        .to_owned();
    let content_range = response
        .headers()
        .get(CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);

    match status {
        206 => {
            let mut body = Vec::new();
            if response
                .take(MAX_STREAM_CHUNK_BYTES + 1)
                .read_to_end(&mut body)
                .is_err()
                || body.len() as u64 > MAX_STREAM_CHUNK_BYTES
            {
                return ProxyResponse::status_only(502, "no-store");
            }
            ProxyResponse {
                status: 206,
                content_type,
                content_range,
                accept_ranges: true,
                cache_control: "no-store",
                body,
            }
        }
        416 => ProxyResponse {
            status: 416,
            content_type,
            content_range,
            accept_ranges: true,
            cache_control: "no-store",
            body: Vec::new(),
        },
        200 => {
            let mut body = Vec::new();
            if response
                .take(MAX_FULL_STREAM_BYTES + 1)
                .read_to_end(&mut body)
                .is_err()
                || body.len() as u64 > MAX_FULL_STREAM_BYTES
            {
                return ProxyResponse::status_only(502, "no-store");
            }
            ProxyResponse {
                status: 200,
                content_type,
                content_range: None,
                accept_ranges: true,
                cache_control: "no-store",
                body,
            }
        }
        _ => ProxyResponse::status_only(502, "no-store"),
    }
}

fn fetch_storyboard(token: &str, entry: &StoryboardEntry, is_head: bool) -> ProxyResponse {
    let Ok(client) = hosts::client() else {
        return ProxyResponse::status_only(502, "no-store");
    };
    let headers = build_header_map(&entry.headers);
    let Ok(response) = client.get(&entry.url).headers(headers).send() else {
        return ProxyResponse::status_only(502, "no-store");
    };
    if !response.status().is_success() {
        return ProxyResponse::status_only(502, "no-store");
    }
    let header_mime = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let mut bytes = Vec::new();
    if response
        .take(MAX_STORYBOARD_BYTES + 1)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() as u64 > MAX_STORYBOARD_BYTES
    {
        return ProxyResponse::status_only(502, "no-store");
    }
    let content_type = if header_mime.starts_with("image/") {
        header_mime
    } else if let Some(inferred) = infer_image_mime(&bytes) {
        inferred.to_owned()
    } else {
        return ProxyResponse::status_only(502, "no-store");
    };

    {
        let mut guard = lock(registry());
        if !guard.storyboard_cache.contains_key(token) {
            if guard.cache_order.len() >= MAX_STORYBOARD_CACHE_ENTRIES
                && let Some(evicted) = guard.cache_order.pop_front()
            {
                guard.storyboard_cache.remove(&evicted);
            }
            guard.cache_order.push_back(token.to_owned());
        }
        guard.storyboard_cache.insert(
            token.to_owned(),
            CachedImage {
                content_type: content_type.clone(),
                bytes: bytes.clone(),
            },
        );
    }

    ProxyResponse {
        status: 200,
        content_type,
        content_range: None,
        accept_ranges: false,
        cache_control: "max-age=3600",
        body: if is_head { Vec::new() } else { bytes },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;
    use std::thread;

    #[test]
    fn bounds_incoming_range_headers_cleanly() {
        assert_eq!(bound_range_header(None), "bytes=0-2097151");
        assert_eq!(bound_range_header(Some("bytes=0-")), "bytes=0-2097151");
        assert_eq!(bound_range_header(Some("bytes=100-499")), "bytes=100-499");
        assert_eq!(
            bound_range_header(Some("bytes=100-99999999")),
            "bytes=100-4194403"
        );
        assert_eq!(
            bound_range_header(Some("bytes=-99999999")),
            "bytes=-4194304"
        );
        assert_eq!(bound_range_header(Some("bytes=-512")), "bytes=-512");
    }

    #[test]
    fn merges_headers_strips_hop_by_hop_and_adds_cookie_fallback() {
        let mut info = HashMap::new();
        info.insert("Referer".to_owned(), "https://example.com/".to_owned());
        info.insert("Host".to_owned(), "bad.example".to_owned());
        info.insert("Range".to_owned(), "bytes=0-10".to_owned());
        info.insert("User-Agent".to_owned(), "InfoAgent".to_owned());

        let mut format = HashMap::new();
        format.insert("user-agent".to_owned(), "FormatAgent".to_owned());
        format.insert("Connection".to_owned(), "keep-alive".to_owned());

        let merged = merge_headers(&info, &format, Some("a=1"), Some("b=2"));
        assert!(
            merged
                .iter()
                .any(|(k, v)| k == "Referer" && v == "https://example.com/")
        );
        assert!(
            merged
                .iter()
                .any(|(k, v)| k.eq_ignore_ascii_case("user-agent") && v == "FormatAgent")
        );
        assert!(merged.iter().any(|(k, v)| k == "Cookie" && v == "b=2"));
        assert!(!merged.iter().any(|(k, _)| k.eq_ignore_ascii_case("host")));
        assert!(!merged.iter().any(|(k, _)| k.eq_ignore_ascii_case("range")));
        assert!(
            !merged
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("connection"))
        );
    }

    #[test]
    fn proxies_stream_ranges_headers_and_caches_storyboards_on_loopback() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        let sb_hits = Arc::new(AtomicUsize::new(0));
        let sb_hits_server = Arc::clone(&sb_hits);

        let handle = thread::spawn(move || {
            for stream in listener.incoming().take(2) {
                let mut stream = stream.expect("accept");
                let mut reader = BufReader::new(stream.try_clone().expect("clone"));
                let mut request_line = String::new();
                reader.read_line(&mut request_line).expect("req line");
                let mut headers = Vec::new();
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).expect("hdr line");
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        break;
                    }
                    headers.push(trimmed.to_ascii_lowercase());
                }
                if request_line.starts_with("GET /video.mp4") {
                    assert!(
                        headers
                            .iter()
                            .any(|h| h == "referer: https://origin.example/")
                    );
                    assert!(headers.iter().any(|h| h == "cookie: sid=xyz"));
                    assert!(headers.iter().any(|h| h == "range: bytes=10-19"));
                    let body = b"0123456789";
                    let resp = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Type: video/mp4\r\nContent-Range: bytes 10-19/100\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    stream.write_all(resp.as_bytes()).expect("write hdr");
                    stream.write_all(body).expect("write body");
                } else if request_line.starts_with("GET /sb.jpg") {
                    sb_hits_server.fetch_add(1, Ordering::Relaxed);
                    let body = [0xFFu8, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    stream.write_all(resp.as_bytes()).expect("write hdr");
                    stream.write_all(&body).expect("write body");
                }
            }
        });

        let headers = vec![
            ("Referer".to_owned(), "https://origin.example/".to_owned()),
            ("Cookie".to_owned(), "sid=xyz".to_owned()),
        ];
        let stream_token = register_stream(
            &format!("http://{addr}/video.mp4"),
            headers.clone(),
            "video/mp4",
        )
        .expect("stream token");
        let sb_token =
            register_storyboard(&format!("http://{addr}/sb.jpg"), headers).expect("sb token");

        let unknown = fetch_asset("s-nonexistent", false, None);
        assert_eq!(unknown.status, 404);

        let chunk = fetch_asset(&stream_token, false, Some("bytes=10-19"));
        assert_eq!(chunk.status, 206);
        assert_eq!(chunk.content_type, "video/mp4");
        assert_eq!(chunk.content_range.as_deref(), Some("bytes 10-19/100"));
        assert!(chunk.accept_ranges);
        assert_eq!(chunk.body, b"0123456789");

        let first_sb = fetch_asset(&sb_token, false, None);
        assert_eq!(first_sb.status, 200);
        assert_eq!(first_sb.content_type, "image/jpeg");
        assert_eq!(first_sb.body, [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10]);

        let second_sb = fetch_asset(&sb_token, false, None);
        assert_eq!(second_sb.status, 200);
        assert_eq!(second_sb.body, first_sb.body);
        assert_eq!(sb_hits.load(Ordering::Relaxed), 1);

        handle.join().expect("server thread");
    }
}
