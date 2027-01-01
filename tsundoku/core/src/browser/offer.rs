//! A download the browser offers: what Tsundoku's extension sends for each one it catches, as it sends it.

use std::fmt;
use std::time::Duration;

use reqwest::Url;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::look::{HOLD, REDIRECT_HOLD};

/// Where the extension caught a download.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum OfferVia {
    /// At its answer's headers, before the browser read any of its body.
    Headers,
    /// Once the browser had started it: a link with the `download` attribute, Save Link As.
    Downloads,
}

/// A header the browser sent with the download's request. Cookies and sign-ins among them stay in memory, for the one
/// request they came for.
#[derive(Clone, Deserialize)]
pub struct SentHeader {
    pub name: String,
    pub value: String,
}

impl fmt::Debug for SentHeader {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SentHeader")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// A download the browser offers. Its `Debug` names only its ID, where it was caught and its site.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    /// The extension's ID for it, which its decision and the browser's end name.
    pub id: String,
    pub via: OfferVia,
    /// The download's address, after any redirect.
    pub url: String,
    /// The address the person followed, before any redirect.
    #[serde(default)]
    pub first_url: Option<String>,
    /// The page it came from.
    #[serde(default)]
    pub page: Option<String>,
    /// The file's name, as the browser gives it.
    #[serde(default)]
    pub name: String,
    /// The size the browser was told, unless the answer was compressed.
    #[serde(default)]
    pub size: Option<u64>,
    /// Its type, as "application/zip".
    #[serde(default)]
    pub kind: String,
    /// Why the extension took it for a download: "attachment", "type" or "started".
    #[serde(default)]
    pub why: String,
    /// "main_frame" or "sub_frame".
    #[serde(default)]
    pub frame: Option<String>,
    /// The container its cookies come from.
    #[serde(default)]
    pub store_id: Option<String>,
    /// The file's local path when caught via `downloads.onCreated`, never logged or serialized to DB.
    #[serde(default)]
    pub path: Option<String>,
    /// The browser's own download ID when caught via `downloads.onCreated`, used to erase adopted files.
    #[serde(default)]
    pub download_id: Option<u64>,
    /// User held Shift+Alt+click to download again even if Downloaded Before matched.
    #[serde(default)]
    pub skip_duplicate: bool,
    /// What the browser sent with it, cookies included.
    #[serde(default)]
    pub headers: Vec<SentHeader>,
}

impl Offer {
    /// The offer with a name: when a site gives an empty or blank one, the end of the file's address, as browsers do.
    pub fn named(mut self) -> Self {
        if self.name.trim().is_empty() {
            self.name = crate::hosts::name_in_address(&self.url)
                .or_else(|| crate::hosts::name_in_address(self.first_url.as_deref()?))
                .unwrap_or_else(|| "download".to_owned());
        }
        self
    }

    /// How long the extension holds a download at its headers: longer when the address redirected.
    pub fn hold_duration(&self) -> Duration {
        if self.redirected() {
            REDIRECT_HOLD
        } else {
            HOLD
        }
    }
    /// The site it comes from as the person sees it: the page's host, else the file's, without "www.".
    pub fn site(&self) -> String {
        self.page
            .as_deref()
            .and_then(host_of)
            .or_else(|| host_of(&self.url))
            .unwrap_or_default()
    }

    /// The host the file is asked of, for the log.
    pub fn file_site(&self) -> String {
        host_of(&self.url).unwrap_or_default()
    }

    /// Whether the address the person followed redirected to the file's.
    pub fn redirected(&self) -> bool {
        self.first_url
            .as_deref()
            .is_some_and(|first| first != self.url)
    }

    /// Whether the extension caught a `.torrent` response or filename.
    pub fn is_torrent(&self) -> bool {
        self.kind.eq_ignore_ascii_case("application/x-bittorrent")
            || self.name.to_ascii_lowercase().ends_with(".torrent")
    }
}

impl fmt::Debug for Offer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Offer")
            .field("id", &self.id)
            .field("via", &self.via)
            .field("site", &self.file_site())
            .finish_non_exhaustive()
    }
}

/// What kind of video stream or media file the browser extension detected on a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StreamKind {
    Hls,
    Dash,
    Progressive,
}

/// A video stream detected on a browser page and sent to Pending via `sendStream` (`Try This Video` / `Send Media`).
/// Request headers (`Referer`, `Origin`, `User-Agent`, `Cookie`, `Authorization`) stay in memory only.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserStream {
    pub url: String,
    pub kind: StreamKind,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub mime: String,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub resolution: Option<String>,
    #[serde(default)]
    pub page_url: Option<String>,
    #[serde(default)]
    pub page_title: Option<String>,
    #[serde(default)]
    pub store_id: Option<String>,
    #[serde(default)]
    pub headers: Vec<SentHeader>,
}

impl BrowserStream {
    /// The site it comes from as the user sees it: the page's host, else the stream's, without "www.".
    pub fn site(&self) -> String {
        self.page_url
            .as_deref()
            .and_then(host_of)
            .or_else(|| host_of(&self.url))
            .unwrap_or_default()
    }

    /// The host serving the stream playlist or file.
    pub fn stream_site(&self) -> String {
        host_of(&self.url).unwrap_or_default()
    }
}

impl fmt::Debug for BrowserStream {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BrowserStream")
            .field("kind", &self.kind)
            .field("site", &self.stream_site())
            .field("resolution", &self.resolution)
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

/// Maximum images accepted in a single `sendImages` batch from the browser extension.
pub const MAX_SEND_IMAGES: usize = 500;

/// An image discovered on a page by the browser extension's bulk image scanner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserImage {
    pub url: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
}

/// A batch of scanned images sent from the extension popup's Images tab via `sendImages`.
/// Request headers (`Referer`, `Origin`, `Cookie`, etc.) stay strictly in memory.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserImageBatch {
    #[serde(default)]
    pub images: Vec<BrowserImage>,
    #[serde(default)]
    pub page_url: Option<String>,
    #[serde(default)]
    pub page_title: Option<String>,
    #[serde(default)]
    pub store_id: Option<String>,
    #[serde(default)]
    pub package_name: Option<String>,
    #[serde(default)]
    pub headers: Vec<SentHeader>,
}

impl BrowserImageBatch {
    /// The site this batch came from: the page's host, else the first image's, without "www.".
    pub fn site(&self) -> String {
        self.page_url
            .as_deref()
            .and_then(host_of)
            .or_else(|| self.images.first().and_then(|img| host_of(&img.url)))
            .unwrap_or_default()
    }
}

impl fmt::Debug for BrowserImageBatch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BrowserImageBatch")
            .field("count", &self.images.len())
            .field("site", &self.site())
            .field("has_package", &self.package_name.is_some())
            .finish_non_exhaustive()
    }
}

/// A web address's host, without "www.".
pub(crate) fn host_of(address: &str) -> Option<String> {
    let url = Url::parse(address).ok()?;
    let host = url.host_str()?;
    Some(host.strip_prefix("www.").unwrap_or(host).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(json: &str) -> Offer {
        serde_json::from_str(json).expect("an offer")
    }

    #[test]
    fn reads_the_extensions_offer() {
        let read = offer(
            r#"{"id":"o1-1","via":"headers","url":"https://files.example.com/a.zip?token=secret",
                "firstUrl":"https://www.example.com/get/1","name":"a.zip","size":1024,"kind":"application/zip",
                "why":"attachment","page":"https://www.example.com/post/1","storeId":"firefox-default",
                "frame":"main_frame","headers":[{"name":"Cookie","value":"session=secret"}]}"#,
        );
        assert_eq!(read.via, OfferVia::Headers);
        assert_eq!(read.size, Some(1024));
        assert_eq!(read.site(), "example.com", "the page's site");
        assert_eq!(read.file_site(), "files.example.com");
        assert!(read.redirected());
        let shown = format!("{read:?}");
        assert!(!shown.contains("secret"), "{shown}");

        // A download the browser started, with what it doesn't know left out.
        let started = offer(
            r#"{"id":"o2","via":"downloads","url":"https://example.org/b.bin","firstUrl":"https://example.org/b.bin",
                "name":"b.bin","size":null,"kind":"","why":"started","page":null,"storeId":null,"frame":null,
                "headers":[]}"#,
        );
        assert_eq!(started.site(), "example.org", "the file's site");
        assert!(!started.redirected());
        assert_eq!(started.size, None);
    }

    #[test]
    fn a_nameless_offer_is_named_after_its_address() {
        let named = |name: &str, url: &str| {
            let json = serde_json::json!({
                "id": "o3", "via": "headers", "url": url, "firstUrl": "https://example.com/get/first.zip",
                "name": name, "page": "https://example.com/post",
            });
            offer(&json.to_string()).named().name
        };
        let installer = "https://files.example.com/lch/Silver%20Palace_1.2.8.exe?";
        assert_eq!(named("", installer), "Silver Palace_1.2.8.exe");
        assert_eq!(named("  ", installer), "Silver Palace_1.2.8.exe");
        assert_eq!(named("a.zip", installer), "a.zip", "the site's own name");
        assert_eq!(named("", "https://files.example.com/"), "first.zip");
    }

    #[test]
    fn reads_browser_stream_without_leaking_headers_in_debug() {
        let stream: BrowserStream = serde_json::from_str(
            r#"{
                "url":"https://cdn.example.com/hls/master.m3u8?token=secret",
                "kind":"hls",
                "name":"master.m3u8",
                "mime":"application/vnd.apple.mpegurl",
                "size":null,
                "resolution":"1080p",
                "pageUrl":"https://www.vod.example.org/watch/42",
                "pageTitle":"Episode 1",
                "storeId":"firefox-container-1",
                "headers":[{"name":"Cookie","value":"session=secret"}]
            }"#,
        )
        .expect("a stream");
        assert_eq!(stream.kind, StreamKind::Hls);
        assert_eq!(stream.site(), "vod.example.org");
        assert_eq!(stream.stream_site(), "cdn.example.com");
        let debug = format!("{stream:?}");
        assert!(!debug.contains("secret"), "{debug}");
    }

    #[test]
    fn reads_browser_image_batch_without_leaking_headers_in_debug() {
        let batch: BrowserImageBatch = serde_json::from_str(
            r#"{
                "images": [
                    {
                        "url": "https://cdn.example.com/img/01.jpg?token=secret",
                        "name": "01.jpg",
                        "format": "jpg",
                        "width": 1920,
                        "height": 1080
                    }
                ],
                "pageUrl": "https://www.gallery.example.org/album/7",
                "pageTitle": "Album 7",
                "storeId": "firefox-default",
                "packageName": "Album 7",
                "headers": [
                    { "name": "Referer", "value": "https://www.gallery.example.org/album/7" },
                    { "name": "Cookie", "value": "session=secret" }
                ]
            }"#,
        )
        .expect("an image batch");
        assert_eq!(batch.images.len(), 1);
        assert_eq!(batch.site(), "gallery.example.org");
        assert_eq!(batch.package_name.as_deref(), Some("Album 7"));
        let debug = format!("{batch:?}");
        assert!(!debug.contains("secret"), "{debug}");
        assert!(!debug.contains("session="), "{debug}");
    }
}
