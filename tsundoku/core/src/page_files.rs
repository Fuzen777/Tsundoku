//! Look for Files on This Page: what a page no tool supports shows or links to, for the user to pick from. Files (images,
//! videos, archives…) and links Tsundoku supports, each once, on that page alone: nothing is followed further. Asked for
//! by the user each time, never by the clipboard watcher.
//!
//! The page is what the browser had when it was sent (`SentPage`, from the extension's Send This Page), signed in and
//! loaded, or else its HTML as the site gives it to anyone, which misses what scripts add later.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::io::Read;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use regex::Regex;
use reqwest::Url;
use reqwest::header::CONTENT_TYPE;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::browser::look::{is_web, web_address};
use crate::cancel::CancelToken;
use crate::file_types::{self, FileType};
use crate::hosts::{self, html_text, percent_decode, safe_name};
use crate::metadata::{PreviewError, normalize_link};
use crate::mirrors;
use crate::sites;
use crate::sync::lock;
use crate::torrents::links::MagnetLink;
use crate::torrents::web_links::is_torrent_link;

/// The most items a page gives.
pub const MOST_ITEMS: usize = 2000;
/// The most of a page's HTML that is read.
const MOST_PAGE_BYTES: u64 = 10 * 1024 * 1024;
/// How long the site may take to answer.
const PAGE_TIMEOUT: Duration = Duration::from_secs(30);
/// How many pages the extension sent are kept, in memory only, for the button on their links.
const SENT_KEPT: usize = 20;
/// An image known to be smaller than this both ways is an icon or a tracker's pixel, and left out.
const SMALLEST_IMAGE: u32 = 64;
/// The longest name an item keeps.
const LONGEST_NAME: usize = 200;
/// The group of links, beside the file types'.
pub const LINKS: &str = "links";
/// Files that are pages themselves, which a link to one doesn't make worth listing.
const PAGE_EXTENSIONS: [&str; 4] = ["html", "htm", "xhtml", "mhtml"];

/// What a page's element shows or links to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Element {
    #[default]
    Link,
    Image,
    Video,
    Audio,
}

/// One address on a page, before it's told whether it's worth listing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Found {
    pub url: String,
    pub element: Element,
    /// A link's words, or an image's description.
    pub text: String,
    /// The link downloads what it leads to (`download`), whatever its address looks like.
    pub download: bool,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// A page as the browser showed it, sent with its link by the extension. Kept in memory only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SentPage {
    pub url: String,
    pub title: String,
    pub found: Vec<Found>,
    pub store_id: Option<String>,
    /// The browser it came from, which the bridge fills in.
    #[serde(skip)]
    pub browser: Option<String>,
}

/// What Look for Files on This Page found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PageFiles {
    /// The page's address, after any redirect.
    pub url: String,
    pub title: String,
    /// The site's domain, without "www.".
    pub site: String,
    /// Read from what the browser sent, rather than by Tsundoku.
    pub from_browser: bool,
    pub items: Vec<PageItem>,
}

/// A file or a supported link on the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PageItem {
    pub url: String,
    pub name: String,
    /// The file type it goes under (Settings → File Types), or "links" for a supported link.
    pub group: String,
    /// Where it is: its domain, or for a link the site's own name.
    pub site: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// What to add of the page looked at for a link.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PagePicks {
    pub link: String,
    /// The link in Pending, which leaves once its page's files are added.
    #[ts(type = "number | null")]
    pub pending_id: Option<i64>,
    /// The items picked, by address.
    pub urls: Vec<String>,
    pub package_name: String,
}

/// What adding from a page did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AddedFromPage {
    /// Files and links added to Pending.
    pub added: u32,
    pub torrents: u32,
    pub already_here: u32,
}

/// The pages looked at and those the browser sent, by their link.
#[derive(Default)]
pub struct PageFinder {
    sent: Mutex<VecDeque<(String, SentPage)>>,
    looked: Mutex<HashMap<String, Looked>>,
    /// The names of the sites the tools read, listed by them once.
    site_names: OnceLock<BTreeSet<String>>,
}

/// A page looked at, kept for what's picked from it.
#[derive(Debug, Clone)]
pub struct Looked {
    pub files: PageFiles,
    pub browser: Option<String>,
    pub store_id: Option<String>,
}

impl PageFinder {
    /// Keeps a page the browser sent, until its button is pressed or newer ones take its place.
    pub fn keep(&self, page: SentPage) {
        let Some(link) = normalize_link(&page.url) else {
            return;
        };
        let mut sent = lock(&self.sent);
        sent.retain(|(kept, _)| *kept != link);
        sent.push_back((link, page));
        while sent.len() > SENT_KEPT {
            sent.pop_front();
        }
    }

    /// What `link`'s page holds: as the browser sent it, else as the site answers now. `site_names` lists the names of
    /// the sites the tools read, asked once.
    pub fn look(
        &self,
        link: &str,
        types: &[FileType],
        site_names: impl FnOnce() -> BTreeSet<String>,
        cancel: &CancelToken,
    ) -> Result<PageFiles, PreviewError> {
        let link = normalize_link(link).ok_or(PreviewError::InvalidLink)?;
        let sent = lock(&self.sent)
            .iter()
            .find(|(kept, _)| *kept == link)
            .map(|(_, page)| page.clone());
        let from_browser = sent.is_some();
        let page = match sent {
            Some(page) => page,
            None => read_page(&link, cancel)?,
        };
        let names = match self.site_names.get() {
            Some(names) => names,
            None => {
                let names = site_names();
                // Listed by no tool (none set up yet, say): asked again next time.
                if names.is_empty() {
                    &BTreeSet::new()
                } else {
                    self.site_names.get_or_init(|| names)
                }
            }
        };
        if cancel.is_cancelled() {
            return Err(PreviewError::Cancelled);
        }
        let files = files_of(&page, from_browser, types, names).ok_or(PreviewError::InvalidLink)?;
        lock(&self.looked).insert(
            link,
            Looked {
                files: files.clone(),
                browser: page.browser,
                store_id: page.store_id,
            },
        );
        Ok(files)
    }

    /// The page `look` answered for `link`.
    pub fn looked(&self, link: &str) -> Option<Looked> {
        lock(&self.looked).get(&normalize_link(link)?).cloned()
    }

    /// Forgets `link`'s page, once what was picked from it was added.
    pub fn forget(&self, link: &str) {
        let Some(link) = normalize_link(link) else {
            return;
        };
        lock(&self.looked).remove(&link);
        lock(&self.sent).retain(|(kept, _)| *kept != link);
    }
}

fn read_page(link: &str, cancel: &CancelToken) -> Result<SentPage, PreviewError> {
    let network = |error: reqwest::Error| PreviewError::Network {
        detail: error.without_url().to_string(),
    };
    let response = hosts::client()?
        .get(link)
        .timeout(PAGE_TIMEOUT)
        .send()
        .map_err(network)?;
    if cancel.is_cancelled() {
        return Err(PreviewError::Cancelled);
    }
    if !response.status().is_success() {
        return Err(PreviewError::Unavailable {
            detail: response.status().to_string(),
        });
    }
    let url = response.url().to_string();
    let is_page = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_none_or(|kind| kind.to_ascii_lowercase().contains("html"));
    let mut html = Vec::new();
    if is_page {
        response
            .take(MOST_PAGE_BYTES)
            .read_to_end(&mut html)
            .map_err(|error| PreviewError::Network {
                detail: error.to_string(),
            })?;
    }
    Ok(page_of(&String::from_utf8_lossy(&html), url))
}

fn pattern(cell: &'static OnceLock<Regex>, text: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(text).expect("a pattern of ours"))
}

/// The attributes of a tag, by name in lowercase, their entities turned back into characters. The first of a name wins,
/// as in a browser.
fn attributes(tag: &str) -> HashMap<String, String> {
    static ATTRIBUTE: OnceLock<Regex> = OnceLock::new();
    let mut attributes = HashMap::new();
    for found in pattern(
        &ATTRIBUTE,
        r#"(?s)([a-zA-Z][a-zA-Z0-9_:-]*)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+)))?"#,
    )
    .captures_iter(tag)
    {
        let value = (2..=4)
            .find_map(|group| found.get(group))
            .map_or("", |value| value.as_str());
        attributes
            .entry(found[1].to_ascii_lowercase())
            .or_insert_with(|| html_text(value.trim()));
    }
    attributes
}

/// The largest picture a `srcset` offers.
fn largest_of(srcset: &str) -> Option<&str> {
    static CANDIDATE: OnceLock<Regex> = OnceLock::new();
    let mut largest: Option<(f64, &str)> = None;
    for found in pattern(
        &CANDIDATE,
        r"([^\s,]\S*[^\s,])(?:\s+([0-9.]+)[wx])?\s*(?:,|$)",
    )
    .captures_iter(srcset)
    {
        let size = found
            .get(2)
            .and_then(|size| size.as_str().parse().ok())
            .unwrap_or(1.0);
        let url = found.get(1).map_or("", |url| url.as_str());
        if largest.is_none_or(|(best, _)| size > best) {
            largest = Some((size, url));
        }
    }
    largest.map(|(_, url)| url)
}

/// An address on a page as a whole one: a magnet link as it is, any other from the page's.
fn whole_address(base: Option<&Url>, address: &str) -> Option<String> {
    if MagnetLink::parse(address).is_some() {
        return Some(address.to_owned());
    }
    let address = base?.join(address).ok().filter(is_web)?;
    Some(address.to_string())
}

/// What a page's HTML shows and links to, in its order. Read tag by tag, without building the page.
fn page_of(html: &str, url: String) -> SentPage {
    static IGNORED: OnceLock<Regex> = OnceLock::new();
    static TAG: OnceLock<Regex> = OnceLock::new();
    static ANY_TAG: OnceLock<Regex> = OnceLock::new();
    let title = hosts::title_of(html).unwrap_or_default();
    let html = pattern(
        &IGNORED,
        r"(?is)<!--.*?-->|<script\b.*?</script\s*>|<style\b.*?</style\s*>|<template\b.*?</template\s*>",
    )
    .replace_all(html, " ");
    let mut base = Url::parse(&url).ok();
    let mut found: Vec<Found> = Vec::new();
    // The link being read: its place in `found`, and where its words start.
    let mut open: Option<(usize, usize)> = None;
    // What a <source> is of: the <video> or <audio> it's in, or a <picture>.
    let mut source_of = Element::Image;
    for tag in pattern(
        &TAG,
        r#"(?is)<(/?)(a|img|picture|video|audio|source|embed|base|meta)\b((?:"[^"]*"|'[^']*'|[^'">])*)>"#,
    )
    .captures_iter(&html)
    {
        let whole = tag.get(0).expect("the whole match");
        let name = tag[2].to_ascii_lowercase();
        if &tag[1] == "/" {
            match name.as_str() {
                "a" => {
                    if let Some((link, start)) = open.take() {
                        let words = pattern(&ANY_TAG, r"(?s)<[^>]*>")
                            .replace_all(&html[start..whole.start()], " ");
                        found[link].text = html_text(&words)
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                    }
                }
                "video" | "audio" => source_of = Element::Image,
                _ => {}
            }
            continue;
        }
        let attributes = attributes(&tag[3]);
        let get = |name: &str| {
            attributes
                .get(name)
                .map(String::as_str)
                .filter(|value| !value.is_empty())
        };
        let (address, element) = match name.as_str() {
            "base" => {
                if let Some(joined) = get("href")
                    .zip(base.as_ref())
                    .and_then(|(address, base)| base.join(address).ok())
                {
                    base = Some(joined);
                }
                continue;
            }
            "a" => (get("href"), Element::Link),
            "img" => (
                get("srcset")
                    .or_else(|| get("data-srcset"))
                    .and_then(largest_of)
                    .or_else(|| LAZY_SOURCES.iter().find_map(|name| get(name)))
                    .or_else(|| get("src")),
                Element::Image,
            ),
            "video" => {
                source_of = Element::Video;
                (get("src"), Element::Video)
            }
            "audio" => {
                source_of = Element::Audio;
                (get("src"), Element::Audio)
            }
            "source" => (
                get("src").or_else(|| get("srcset").and_then(largest_of)),
                source_of,
            ),
            "embed" => (get("src"), Element::Link),
            "meta" => match get("property").or_else(|| get("name")) {
                Some("og:image" | "og:image:url" | "twitter:image") => {
                    (get("content"), Element::Image)
                }
                Some("og:video" | "og:video:url" | "og:video:secure_url") => {
                    (get("content"), Element::Link)
                }
                Some("og:audio" | "og:audio:url") => (get("content"), Element::Audio),
                _ => continue,
            },
            _ => continue,
        };
        if name == "a" {
            open = None;
        }
        let Some(url) = address.and_then(|address| whole_address(base.as_ref(), address)) else {
            continue;
        };
        // A link to a picture shows a thumbnail of it.
        if element == Element::Image
            && open.is_some_and(|(link, _)| extension_of(&found[link].url).is_some_and(is_image))
        {
            continue;
        }
        let pixels = |name| get(name).and_then(|value| value.parse().ok());
        found.push(Found {
            url,
            element,
            text: get("alt").unwrap_or_default().to_owned(),
            download: name == "a" && attributes.contains_key("download"),
            width: pixels("width"),
            height: pixels("height"),
        });
        if name == "a" {
            open = Some((found.len() - 1, whole.end()));
        }
    }
    SentPage {
        url,
        title,
        found,
        ..SentPage::default()
    }
}

/// Where pages that load their pictures late keep the real address, the fullest first.
const LAZY_SOURCES: [&str; 5] = [
    "data-full-src",
    "data-original",
    "data-lazy-src",
    "data-src",
    "data-url",
];

fn is_image(extension: String) -> bool {
    file_types::defaults()
        .iter()
        .any(|kind| kind.id == file_types::IMAGES && kind.extensions.contains(&extension))
}

/// The last part of an address's path, readable: "Spring Pack.zip".
fn file_name_of(address: &str) -> Option<String> {
    let url = Url::parse(address).ok()?;
    let last = url.path_segments()?.rfind(|part| !part.is_empty())?;
    let name = percent_decode(last);
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

fn extension_of(address: &str) -> Option<String> {
    let name = file_name_of(address)?;
    Path::new(&name)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
}

fn domain_of(address: &str) -> String {
    web_address(address)
        .and_then(|url| url.host_str().map(str::to_owned))
        .map(|host| host.strip_prefix("www.").unwrap_or(&host).to_owned())
        .unwrap_or_default()
}

/// The name of the site that reads `address`, when Tsundoku supports it: a file host or a mirror page, a sign-in site by its domain,
/// or a site one of the tools lists under its domain's name ("vimeo" for vimeo.com). A site's front page has nothing to
/// download, and a link to the page's own site is left out, since no tool reads that page.
fn supported_site(address: &str, page_site: &str, names: &BTreeSet<String>) -> Option<String> {
    let url = web_address(address)?;
    if url.path().trim_matches('/').is_empty() && url.query().is_none() {
        return None;
    }
    if mirrors::is_supported_mirror(address) || mirrors::is_mirror_page(address) {
        return Some(mirrors::display_host_name(address, None));
    }
    let canonical = sites::canonical_site("", "", address);
    if canonical.key == page_site {
        return None;
    }
    let known = sites::sign_in_site(address).is_some()
        || sites::prefers_images(address)
        || names.contains(&canonical.key)
        || names.contains(&canonical.stem.to_lowercase());
    known.then(|| sites::site_of(address).map_or_else(|| domain_of(address), |site| site.name))
}

/// What's worth listing of a page, each address once, in the page's order. `None` when the page has no web address.
fn files_of(
    page: &SentPage,
    from_browser: bool,
    types: &[FileType],
    names: &BTreeSet<String>,
) -> Option<PageFiles> {
    let address = web_address(&page.url)?;
    let page_site = sites::canonical_site("", "", address.as_str()).key;
    let site = domain_of(address.as_str());
    let mut places: HashMap<String, usize> = HashMap::new();
    let mut left_out: HashSet<String> = HashSet::new();
    let mut items: Vec<PageItem> = Vec::new();
    for found in &page.found {
        let Some(url) = without_fragment(&found.url) else {
            continue;
        };
        if let Some(&place) = places.get(&url) {
            let item = &mut items[place];
            item.width = item.width.max(found.width);
            item.height = item.height.max(found.height);
            continue;
        }
        if left_out.contains(&url) || items.len() >= MOST_ITEMS {
            continue;
        }
        match item_of(found, &url, &page_site, types, names) {
            Some(item) => {
                places.insert(url, items.len());
                items.push(item);
            }
            // A picture left out for its size may be shown larger further down.
            None if found.element == Element::Link => {
                left_out.insert(url);
            }
            None => {}
        }
    }
    let title = short(page.title.trim());
    Some(PageFiles {
        title: if title.is_empty() {
            site.clone()
        } else {
            title
        },
        url: address.to_string(),
        site,
        from_browser,
        items,
    })
}

fn without_fragment(address: &str) -> Option<String> {
    if MagnetLink::parse(address).is_some() {
        return Some(address.to_owned());
    }
    let mut url = web_address(address)?;
    url.set_fragment(None);
    Some(url.to_string())
}

fn item_of(
    found: &Found,
    url: &str,
    page_site: &str,
    types: &[FileType],
    names: &BTreeSet<String>,
) -> Option<PageItem> {
    let item = |name: String, group: &str, site: String| PageItem {
        url: url.to_owned(),
        name,
        group: group.to_owned(),
        site,
        width: found.width,
        height: found.height,
    };
    let words = short(found.text.trim());
    let link = |site: String| {
        let name = if words.is_empty() {
            file_name_of(url).unwrap_or_else(|| site.clone())
        } else {
            words.clone()
        };
        item(name, LINKS, site)
    };
    if let Some(magnet) = MagnetLink::parse(url) {
        let name = if words.is_empty() {
            crate::browser::magnet_display_name(url)
        } else {
            words.clone()
        };
        return (!magnet.key().is_empty()).then(|| item(name, LINKS, "Magnet Link".to_owned()));
    }
    if is_torrent_link(url) {
        return Some(link("Torrent".to_owned()));
    }
    let extension = extension_of(url);
    let known_type = extension
        .as_deref()
        .and_then(|extension| {
            types
                .iter()
                .find(|kind| kind.extensions.iter().any(|known| known == extension))
        })
        .map(|kind| kind.id.as_str());
    let named = |fallback: &str| {
        let name = file_name_of(url).unwrap_or_default();
        let name = safe_name(&short(&name));
        if name.is_empty() {
            format!("file.{fallback}")
        } else if known_type.is_none() {
            format!("{name}.{fallback}")
        } else {
            name
        }
    };
    let (group, fallback) = match found.element {
        Element::Image => {
            let is_small = |side: Option<u32>| side.is_some_and(|side| side < SMALLEST_IMAGE);
            if is_small(found.width) && is_small(found.height) {
                return None;
            }
            (file_types::IMAGES, "jpg")
        }
        Element::Video => (file_types::VIDEOS, "mp4"),
        Element::Audio => ("audio", "mp3"),
        Element::Link => {
            // A host's link may end in a file's name while leading to its page.
            if let Some(site) = supported_site(url, page_site, names) {
                return Some(link(site));
            }
            let is_page = extension
                .as_deref()
                .is_some_and(|extension| PAGE_EXTENSIONS.contains(&extension));
            if !found.download && (is_page || known_type.is_none()) {
                return None;
            }
            let name = safe_name(&short(&file_name_of(url).unwrap_or_default()));
            let name = if name.is_empty() {
                "file".to_owned()
            } else {
                name
            };
            return Some(item(
                name,
                known_type.unwrap_or(file_types::OTHER),
                domain_of(url),
            ));
        }
    };
    Some(item(
        named(fallback),
        known_type.unwrap_or(group),
        domain_of(url),
    ))
}

fn short(text: &str) -> String {
    text.chars().take(LONGEST_NAME).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosts::test_server::{Reply, TestServer};

    const PAGE: &str = r##"<!doctype html><html><head><title>Spring &amp; Sketchbook</title>
        <meta property="og:image" content="/art/cover.jpg">
        <script>var hidden = '<a href="/never.zip">no</a>'</script></head><body>
        <!-- <a href="/commented.zip">no</a> -->
        <a href="/">Home</a> <a href="about.html">About</a> <a href="/shop?item=2">Shop</a> <a href="#top">Top</a>
        <a href="files/Full%20Pack.zip"><b>The full</b> pack</a> <a href="files/Full%20Pack.zip#again">Again</a>
        <a download href="/get/42">Brushes</a>
        <a href="/art/page-01.png"><img src="/thumbs/page-01.png" width="200" height="300"></a>
        <img data-src='/art/lazy.webp' src="data:image/gif;base64,R0" alt="Lazy">
        <img srcset="/art/s.jpg 400w, /art/l.jpg 1600w, /art/m.jpg 800w" src="/art/s.jpg">
        <img src="/icons/rss.png" width=16 height=16> <img src="/render?id=7">
        <video poster="/p.jpg"><source src="//cdn.example.net/timelapse.mp4" type="video/mp4"></video>
        <a href="https://youtu.be/jNQXAC9IVRw">Making of the Sketchbook</a>
        <a href="https://gofile.io/d/abc123">Extras</a> <a href="https://vimeo.com/76979871">Talk</a>
        <a href="https://vimeo.com/">Vimeo</a> <a href="https://unknown.example.org/page">Friend</a>
        <a href="/pack.torrent">Torrent</a> <a href="mailto:me@example.com">Mail</a> <a href="javascript:x()">x</a>
        <a href="magnet:?xt=urn:btih:e4f19cf636409b72571766c2ae89c98fc21a109d&amp;dn=Ubuntu">Magnet</a>
        </body></html>"##;

    fn names() -> BTreeSet<String> {
        ["vimeo", "youtube"].map(str::to_owned).into()
    }

    fn listed(page: &SentPage) -> Vec<(String, String, String)> {
        files_of(page, false, file_types::defaults(), &names())
            .unwrap()
            .items
            .into_iter()
            .map(|item| (item.group, item.name, item.url))
            .collect()
    }

    fn row(group: &str, name: &str, url: &str) -> (String, String, String) {
        (group.to_owned(), name.to_owned(), url.to_owned())
    }

    #[test]
    fn lists_a_pages_files_and_supported_links_once_and_no_other_page() {
        let page = page_of(PAGE, "https://www.example.com/sketchbook/".to_owned());
        assert_eq!(page.title, "Spring & Sketchbook");
        assert_eq!(
            listed(&page),
            [
                row(
                    "images",
                    "cover.jpg",
                    "https://www.example.com/art/cover.jpg"
                ),
                row(
                    "archives",
                    "Full Pack.zip",
                    "https://www.example.com/sketchbook/files/Full%20Pack.zip"
                ),
                row("other", "42", "https://www.example.com/get/42"),
                row(
                    "images",
                    "page-01.png",
                    "https://www.example.com/art/page-01.png"
                ),
                row(
                    "images",
                    "lazy.webp",
                    "https://www.example.com/art/lazy.webp"
                ),
                row("images", "l.jpg", "https://www.example.com/art/l.jpg"),
                row(
                    "images",
                    "render.jpg",
                    "https://www.example.com/render?id=7"
                ),
                row(
                    "videos",
                    "timelapse.mp4",
                    "https://cdn.example.net/timelapse.mp4"
                ),
                row(
                    "links",
                    "Making of the Sketchbook",
                    "https://youtu.be/jNQXAC9IVRw"
                ),
                row("links", "Extras", "https://gofile.io/d/abc123"),
                row("links", "Talk", "https://vimeo.com/76979871"),
                row("links", "Torrent", "https://www.example.com/pack.torrent"),
                row(
                    "links",
                    "Magnet",
                    "magnet:?xt=urn:btih:e4f19cf636409b72571766c2ae89c98fc21a109d&dn=Ubuntu"
                ),
            ]
        );
    }

    #[test]
    fn leaves_out_the_pages_own_site_and_follows_its_base() {
        let page = page_of(
            r#"<base href="https://files.example.com/a/"><a href="b.7z">b</a>
               <a href="https://player.vimeo.com/video/1">same site</a>"#,
            "https://vimeo.com/about".to_owned(),
        );
        assert_eq!(
            listed(&page),
            [row("archives", "b.7z", "https://files.example.com/a/b.7z")]
        );
        assert_eq!(
            files_of(&page, false, file_types::defaults(), &names())
                .unwrap()
                .title,
            "vimeo.com",
            "a page without a title goes by its site"
        );
    }

    #[test]
    fn reads_the_page_itself_unless_the_browser_sent_it() {
        let server = TestServer::start(|request| match request.path.as_str() {
            "/gone" => Reply::new(404, "Gone"),
            _ => Reply::new(200, r#"<title>Plain</title><a href="/a.zip">a</a>"#)
                .with("Content-Type", "text/html; charset=utf-8"),
        });
        let finder = PageFinder::default();
        let cancel = CancelToken::new();
        let look = |link: &str| finder.look(link, file_types::defaults(), names, &cancel);
        let link = server.url("/page");

        let read = look(&link).unwrap();
        assert_eq!((read.title.as_str(), read.from_browser), ("Plain", false));
        assert_eq!(read.items.len(), 1);
        assert!(matches!(
            look(&server.url("/gone")),
            Err(PreviewError::Unavailable { .. })
        ));

        finder.keep(SentPage {
            url: link.clone(),
            title: "Signed In".to_owned(),
            found: vec![
                Found {
                    url: server.url("/members.zip"),
                    ..Found::default()
                },
                Found {
                    url: server.url("/photo.jpg"),
                    element: Element::Image,
                    width: Some(1200),
                    height: Some(800),
                    ..Found::default()
                },
            ],
            store_id: Some("firefox-container-2".to_owned()),
            browser: Some("Zen".to_owned()),
        });
        let sent = look(&link).unwrap();
        assert!(sent.from_browser);
        assert_eq!(sent.items.len(), 2);
        assert_eq!(sent.items[1].width, Some(1200));
        assert_eq!(
            finder.looked(&link).unwrap().browser.as_deref(),
            Some("Zen")
        );

        finder.forget(&link);
        assert!(finder.looked(&link).is_none());
        assert!(!look(&link).unwrap().from_browser);
    }

    #[test]
    fn keeps_only_the_latest_pages_sent() {
        let finder = PageFinder::default();
        for number in 0..=SENT_KEPT {
            finder.keep(SentPage {
                url: format!("https://example.com/{number}"),
                ..SentPage::default()
            });
        }
        let kept = lock(&finder.sent);
        assert_eq!(kept.len(), SENT_KEPT);
        assert_eq!(kept[0].0, "https://example.com/1");
    }
}
