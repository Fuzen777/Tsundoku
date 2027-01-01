//! Batch URL matching against Tsundoku's History, Pending links, Download Queue, and Torrents for browser extension
//! page restyling (`downloaded` > `queued`). Never launches Tsundoku when closed.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use reqwest::Url;
use serde::{Deserialize, Serialize};

use super::file_link::FileLink;
use crate::downloads::{DownloadQueue, Hold, QueueItem, QueueState};
use crate::history::{History, PartlyTaken};
use crate::listing;
use crate::metadata::VideoInfo;
use crate::pending::{PendingLink, PendingLinks, PendingState};
use crate::sites;
use crate::torrents::links::MagnetLink;
use crate::torrents::{self, Torrent, TorrentState, Torrents};

/// Maximum number of URLs evaluated in a single `checkUrls` call.
pub const MAX_CHECK_URLS: usize = 500;

/// Maximum distinct bare hosts per batch before falling back to a full History URL scan.
const MAX_HOST_LIKE_CLAUSES: usize = 16;

/// Generic script or route leaf names whose query string identifies the target resource, so `normalize_canonical_url`
/// must never strip query strings on them.
const QUERY_ROUTED_LEAVES: &[&str] = &[
    "index.php",
    "watch",
    "watch.php",
    "view.php",
    "show.php",
    "post.php",
    "download.php",
    "file.php",
    "get.php",
    "image.php",
    "media.php",
    "member_illust.php",
    "search",
    "results",
    "feed",
    "item",
    "page",
    "redirect",
    "go",
    "out",
    "link",
    "open",
    "dl",
    "download",
    "view",
    "show",
    "post",
    "posts",
    "video",
];

/// Status of a URL in Tsundoku, with `Downloaded` taking precedence over `Queued`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UrlStatus {
    Downloaded,
    Queued,
}

/// What is happening to a link that's in Tsundoku. When several of its downloads differ, the last one here wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LinkState {
    /// It waits in Pending, Downloads or Torrents.
    Pending,
    /// It's paused, it failed, or it waits for something only the person can give, such as a password.
    NeedsYou,
    /// Only some of a post's images and videos were downloaded.
    Partly,
    Downloading,
    Downloaded,
}

/// A link's state, and how far its download is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkMark {
    pub state: LinkState,
    /// From 0 to 1 while it downloads, when it's known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<f64>,
    /// How much of it was downloaded, for a post in part.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub partly: Option<PartlyTaken>,
}

impl LinkMark {
    fn new(state: LinkState) -> Self {
        Self {
            state,
            progress: None,
            partly: None,
        }
    }

    fn downloading(progress: Option<f64>) -> Self {
        Self {
            progress: progress
                .filter(|fraction| fraction.is_finite())
                .map(|fraction| fraction.clamp(0.0, 1.0)),
            ..Self::new(LinkState::Downloading)
        }
    }

    fn of_pending(state: PendingState) -> Self {
        Self::new(match state {
            PendingState::Failed | PendingState::NeedsPassword => LinkState::NeedsYou,
            PendingState::Waiting
            | PendingState::Reading
            | PendingState::Ready
            | PendingState::NeedsPicking => LinkState::Pending,
        })
    }

    /// `None` once it's done: History says whether it's still there.
    fn of_download(item: &QueueItem) -> Option<Self> {
        Some(match item.state {
            QueueState::Done => return None,
            QueueState::Running => Self::downloading(
                item.progress
                    .as_ref()
                    .and_then(|progress| progress.fraction),
            ),
            QueueState::Stopped | QueueState::Failed => Self::new(LinkState::NeedsYou),
            QueueState::Waiting => Self::new(match &item.hold {
                Some(
                    Hold::BrowserCheck { .. } | Hold::NeedsPassword { .. } | Hold::PixivWarning,
                ) => LinkState::NeedsYou,
                _ => LinkState::Pending,
            }),
        })
    }

    /// `None` once its files are complete: History says whether they're still there.
    fn of_torrent(torrent: &Torrent) -> Option<Self> {
        Some(match torrent.state {
            TorrentState::Finished | TorrentState::Seeding | TorrentState::FilesMissing => {
                return None;
            }
            TorrentState::Checking | TorrentState::Downloading => {
                Self::downloading(torrent.progress.as_ref().and_then(|progress| {
                    if torrent.state == TorrentState::Checking {
                        progress.checked.map(f64::from)
                    } else {
                        (progress.wanted > 0)
                            .then_some(progress.done as f64 / progress.wanted as f64)
                    }
                }))
            }
            TorrentState::Stopped | TorrentState::NeedsAttention => Self::new(LinkState::NeedsYou),
            TorrentState::GettingFileList
            | TorrentState::Ready
            | TorrentState::Waiting
            | TorrentState::Moving => Self::new(LinkState::Pending),
        })
    }
}

/// What Tsundoku knows of the links on a page, for Page Restyling.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageCheck {
    /// The links that are in Tsundoku.
    pub statuses: HashMap<String, UrlStatus>,
    /// The same links, with their state in full.
    pub marks: HashMap<String, LinkMark>,
    /// What each link leads to, the same for every address of one work: for those in Tsundoku, and for those a site
    /// known here gives an ID to, in Tsundoku or not.
    pub works: HashMap<String, String>,
    /// The links to a creator's page, with the name every address of theirs shares (`listing::creator_of`).
    pub creators: HashMap<String, String>,
    /// Those of these creators that are in Feeds.
    pub followed: HashSet<String>,
    /// The site and ID the history knows each downloaded link by.
    #[serde(skip)]
    pub(super) known_by: HashMap<String, (String, String)>,
    /// Those of these links a browser file was taken from, which the history has the page's address for.
    #[serde(skip)]
    pub(super) to_files: HashSet<String>,
}

/// What's in Pending, Downloads and Torrents, by each way a link can name it.
#[derive(Default)]
pub(super) struct Queued {
    hashes: HashMap<String, LinkMark>,
    site_ids: HashMap<(String, String), LinkMark>,
    exact: HashMap<String, LinkMark>,
    canonical: HashMap<String, LinkMark>,
    /// The links browser files are taken from, by their fingerprint.
    file_links: HashMap<String, LinkMark>,
}

/// Keeps `mark` under `key`, unless what's there wins over it.
fn keep<K: Eq + Hash>(marks: &mut HashMap<K, LinkMark>, key: K, mark: LinkMark) {
    marks
        .entry(key)
        .and_modify(|kept| {
            if mark.state > kept.state {
                *kept = mark;
            }
        })
        .or_insert(mark);
}

impl Queued {
    fn add_site_id(&mut self, site: &str, id: &str, mark: LinkMark) {
        if site.is_empty() || id.is_empty() {
            return;
        }
        if site == torrents::SITE {
            self.add_hash(id, mark);
        } else {
            keep(&mut self.site_ids, (site.to_owned(), id.to_owned()), mark);
        }
    }

    fn add_hash(&mut self, hash: &str, mark: LinkMark) {
        keep(&mut self.hashes, hash.to_ascii_lowercase(), mark);
    }

    /// A page's or a file's address, or a magnet link.
    fn add_url(&mut self, url: &str, mark: LinkMark) {
        for hash in magnet_hashes(url) {
            self.add_hash(&hash, mark);
        }
        if let Some((site, id)) = extract_site_id(url) {
            self.add_site_id(&site, &id, mark);
        }
        self.add_file_url(url, mark);
    }

    /// The link a browser file is taken from.
    fn add_file_link(&mut self, link: &str, mark: LinkMark) {
        if let Some(link) = FileLink::of(link) {
            keep(&mut self.file_links, link.fingerprint, mark);
            if let Some(address) = link.address {
                keep(&mut self.canonical, address, mark);
            }
        }
    }

    /// An address only the file itself has.
    fn add_file_url(&mut self, url: &str, mark: LinkMark) {
        if let Some(exact) = normalize_exact_url(url) {
            keep(&mut self.exact, exact, mark);
        }
        if let Some(canonical) = normalize_canonical_url(url) {
            keep(&mut self.canonical, canonical, mark);
        }
    }

    pub(super) fn add_pending(&mut self, item: &PendingLink) {
        let mark = LinkMark::of_pending(item.state);
        self.add_url(&item.link, mark);
        if let Some(link) = &item.followed_link {
            self.add_file_link(link, mark);
        }
        if let Some(preview) = &item.preview {
            self.add_video(&preview.video, mark);
        }
    }

    pub(super) fn add_download(&mut self, item: &QueueItem) {
        let Some(mark) = LinkMark::of_download(item) else {
            return;
        };
        self.add_video(&item.video, mark);
        if let Some(direct) = &item.direct {
            for link in std::iter::once(&direct.download_url).chain(&direct.followed_link) {
                self.add_file_link(link, mark);
            }
        }
    }

    fn add_video(&mut self, video: &VideoInfo, mark: LinkMark) {
        self.add_site_id(&video.site, &video.video_id, mark);
        let from_browser = video
            .direct
            .as_ref()
            .is_some_and(|direct| direct.from_browser);
        if !(from_browser && is_front_page(&video.url)) {
            self.add_url(&video.url, mark);
        }
        if let Some(thumbnail) = &video.thumbnail_url {
            self.add_file_url(thumbnail, mark);
        }
    }

    pub(super) fn add_torrent(&mut self, torrent: &Torrent) {
        let Some(mark) = LinkMark::of_torrent(torrent) else {
            return;
        };
        for hash in torrent
            .info_hash
            .iter()
            .chain(torrent.v1_hash.iter())
            .chain(torrent.v2_hash.iter())
        {
            self.add_hash(hash, mark);
        }
        for hash in torrent.link.iter().flat_map(|link| magnet_hashes(link)) {
            self.add_hash(&hash, mark);
        }
    }

    pub(super) fn mark_of(&self, candidate: &Candidate) -> Option<LinkMark> {
        candidate
            .hashes
            .iter()
            .filter_map(|hash| self.hashes.get(hash))
            .chain(
                candidate
                    .site_id
                    .as_ref()
                    .and_then(|pair| self.site_ids.get(pair)),
            )
            .chain(
                candidate
                    .file_link
                    .as_ref()
                    .and_then(|link| self.file_links.get(&link.fingerprint)),
            )
            .chain(candidate.exact.as_ref().and_then(|url| self.exact.get(url)))
            .chain(
                candidate
                    .canonical
                    .as_ref()
                    .and_then(|url| self.canonical.get(url)),
            )
            .max_by_key(|mark| mark.state)
            .copied()
    }
}

#[derive(Debug, Clone)]
pub(super) struct Candidate {
    raw: String,
    hashes: Vec<String>,
    site_id: Option<(String, String)>,
    exact: Option<String>,
    canonical: Option<String>,
    file_link: Option<FileLink>,
}

impl Candidate {
    /// `None` for an address nothing can be known by.
    pub(super) fn of(raw: &str) -> Option<Self> {
        let candidate = Self {
            raw: raw.to_owned(),
            hashes: magnet_hashes(raw),
            site_id: extract_site_id(raw),
            exact: normalize_exact_url(raw),
            canonical: normalize_canonical_url(raw),
            file_link: FileLink::of(raw),
        };
        let known = !candidate.hashes.is_empty()
            || candidate.site_id.is_some()
            || candidate.exact.is_some()
            || candidate.canonical.is_some();
        known.then_some(candidate)
    }

    /// The work a site known here says it is, or the torrent.
    fn known_work(&self) -> Option<String> {
        match (&self.site_id, self.hashes.first()) {
            (Some((site, id)), _) => Some(format!("{site}:{id}")),
            (None, Some(hash)) => Some(format!("{}:{hash}", torrents::SITE)),
            (None, None) => None,
        }
    }
}

/// Extracts lowercase v1/v2 hex info-hashes from a `magnet:?` URL.
pub fn magnet_hashes(url: &str) -> Vec<String> {
    let Some(magnet) = MagnetLink::parse(url) else {
        return Vec::new();
    };
    magnet
        .v1
        .into_iter()
        .chain(magnet.v2)
        .map(|hash| hash.to_ascii_lowercase())
        .collect()
}

/// Extracts `(site, video_id)` from well-known supported site URLs so links match History and Queue regardless of
/// domain aliases (`x.com`/`twitter.com`, `youtu.be`/`youtube.com`), uploader slugs, or tracking parameters.
pub fn extract_site_id(url: &str) -> Option<(String, String)> {
    if let Some(id) = crate::patreon::post_id(url) {
        return Some(("patreon".to_owned(), id));
    }
    if let Some(id) = crate::pixiv_novel::novel_id(url) {
        return Some(("pixiv-novel".to_owned(), id));
    }
    if let Some(id) = crate::hosts::fanbox::post_id(url) {
        return Some(("fanbox".to_owned(), id));
    }
    let parsed = Url::parse(url.trim()).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    let segments: Vec<&str> = parsed
        .path_segments()
        .into_iter()
        .flatten()
        .filter(|segment| !segment.is_empty())
        .collect();

    if sites::on_domain(&host, "youtu.be") {
        let id = segments.first().copied().filter(|id| is_youtube_id(id))?;
        return Some(("youtube".to_owned(), id.to_owned()));
    }
    if sites::on_domain(&host, "youtube.com") || sites::on_domain(&host, "youtube-nocookie.com") {
        let id = match segments.as_slice() {
            ["watch"] => query_param(&parsed, "v").filter(|id| is_youtube_id(id)),
            ["shorts" | "embed" | "live" | "v", id, ..] if is_youtube_id(id) => {
                Some((*id).to_owned())
            }
            _ => None,
        }?;
        return Some(("youtube".to_owned(), id));
    }
    if sites::on_domain(&host, "x.com")
        || sites::on_domain(&host, "twitter.com")
        || sites::on_domain(&host, "fxtwitter.com")
        || sites::on_domain(&host, "vxtwitter.com")
        || sites::on_domain(&host, "fixupx.com")
        || sites::on_domain(&host, "fixvx.com")
    {
        let id = match segments.as_slice() {
            [_, "status" | "statuses", id, ..] | ["i", "web", "status", id, ..]
                if is_digits(id) =>
            {
                Some((*id).to_owned())
            }
            _ => None,
        }?;
        return Some(("twitter".to_owned(), id));
    }
    if sites::on_domain(&host, "instagram.com") {
        let code = match segments.as_slice() {
            ["p" | "reel" | "reels" | "tv", code, ..]
            | [_, "p" | "reel" | "reels" | "tv", code, ..]
                if is_slug(code) =>
            {
                Some((*code).to_owned())
            }
            _ => None,
        }?;
        return Some(("instagram".to_owned(), code));
    }
    if sites::on_domain(&host, "pixiv.net") {
        let segments = strip_two_letter_lang(&segments);
        let id = match segments {
            ["artworks", id, ..] if is_digits(id) => Some((*id).to_owned()),
            ["member_illust.php"] => query_param(&parsed, "illust_id").filter(|id| is_digits(id)),
            _ => None,
        }?;
        return Some(("pixiv".to_owned(), id));
    }
    if sites::on_domain(&host, "redd.it") {
        let id = segments.first().copied().filter(|id| is_alnum(id))?;
        return Some(("reddit".to_owned(), id.to_ascii_lowercase()));
    }
    if sites::on_domain(&host, "reddit.com") {
        let id = match segments.as_slice() {
            ["r" | "user" | "u", _, "comments", id, ..] | ["comments" | "gallery", id, ..]
                if is_alnum(id) =>
            {
                Some(id.to_ascii_lowercase())
            }
            _ => None,
        }?;
        return Some(("reddit".to_owned(), id));
    }
    if sites::on_domain(&host, "danbooru.donmai.us")
        || sites::on_domain(&host, "safebooru.donmai.us")
    {
        if let ["posts", id, ..] = segments.as_slice()
            && is_digits(id)
        {
            return Some(("danbooru".to_owned(), (*id).to_owned()));
        }
        return None;
    }
    if sites::on_domain(&host, "gelbooru.com") {
        return extract_booru_query_id(&parsed, &segments, "gelbooru");
    }
    if sites::on_domain(&host, "rule34.xxx") {
        return extract_booru_query_id(&parsed, &segments, "rule34");
    }
    if sites::on_domain(&host, "safebooru.org") {
        return extract_booru_query_id(&parsed, &segments, "safebooru");
    }
    if sites::on_domain(&host, "e621.net") || sites::on_domain(&host, "e926.net") {
        if let ["posts", id, ..] = segments.as_slice()
            && is_digits(id)
        {
            return Some(("e621".to_owned(), (*id).to_owned()));
        }
        return None;
    }
    if sites::on_domain(&host, "tiktok.com") {
        if let [user, "video" | "photo", id, ..] = segments.as_slice()
            && user.starts_with('@')
            && is_digits(id)
        {
            return Some(("tiktok".to_owned(), (*id).to_owned()));
        }
        return None;
    }
    if sites::on_domain(&host, "vimeo.com") {
        let id = match (host.as_str(), segments.as_slice()) {
            ("player.vimeo.com", ["video", id, ..]) | (_, [id]) if is_digits(id) => {
                Some((*id).to_owned())
            }
            _ => None,
        }?;
        return Some(("vimeo".to_owned(), id));
    }
    if sites::on_domain(&host, "bilibili.com") {
        if let ["video", id, ..] = segments.as_slice()
            && is_bilibili_id(id)
        {
            return Some(("bilibili".to_owned(), (*id).to_owned()));
        }
        return None;
    }
    if sites::on_domain(&host, "nicovideo.jp") {
        if let ["watch", id, ..] = segments.as_slice()
            && is_niconico_id(id)
        {
            return Some(("niconico".to_owned(), (*id).to_owned()));
        }
        return None;
    }
    if sites::on_domain(&host, "nico.ms") {
        if let [id] = segments.as_slice()
            && is_niconico_id(id)
        {
            return Some(("niconico".to_owned(), (*id).to_owned()));
        }
        return None;
    }
    if sites::on_domain(&host, "bsky.app") {
        if let ["profile", _, "post", rkey, ..] = segments.as_slice()
            && is_alnum(rkey)
        {
            return Some(("bluesky".to_owned(), (*rkey).to_owned()));
        }
        return None;
    }
    if sites::on_domain(&host, "wallhaven.cc") {
        if let ["w", id, ..] = segments.as_slice()
            && is_alnum(id)
        {
            return Some(("wallhaven".to_owned(), (*id).to_owned()));
        }
        return None;
    }
    if sites::on_domain(&host, "whvn.cc") {
        if let [id] = segments.as_slice()
            && is_alnum(id)
        {
            return Some(("wallhaven".to_owned(), (*id).to_owned()));
        }
        return None;
    }
    if sites::on_domain(&host, "tumblr.com") {
        let id = match segments.as_slice() {
            ["post", id, ..]
                if host != "www.tumblr.com" && host != "tumblr.com" && is_digits(id) =>
            {
                Some((*id).to_owned())
            }
            [_, id] if is_digits(id) => Some((*id).to_owned()),
            _ => None,
        }?;
        return Some(("tumblr".to_owned(), id));
    }
    None
}

/// Normalizes an HTTP(S) URL while preserving query parameters (scheme → `https`, strips `www.`/`m.`/`mobile.`,
/// clears fragment, trims non-root trailing `/`).
pub fn normalize_exact_url(url: &str) -> Option<String> {
    let parsed = parse_normalized_http(url, false)?;
    Some(parsed.to_string())
}

/// Normalizes an HTTP(S) URL while stripping query strings for signed CDN URLs/direct links, guarded against false
/// positives on structured site URLs (`extract_site_id`) or query-routed endpoints (`index.php?id=...`).
pub fn normalize_canonical_url(url: &str) -> Option<String> {
    if extract_site_id(url).is_some() {
        return None;
    }
    let original = Url::parse(url.trim()).ok()?;
    if !matches!(original.scheme(), "http" | "https") {
        return None;
    }
    let path = original.path();
    if path.is_empty() || path == "/" {
        return None;
    }
    if original.query().is_some()
        && let Some(leaf) = path.rsplit('/').find(|segment| !segment.is_empty())
        && QUERY_ROUTED_LEAVES
            .iter()
            .any(|candidate| leaf.eq_ignore_ascii_case(candidate))
    {
        return None;
    }
    let parsed = parse_normalized_http(url, true)?;
    Some(parsed.to_string())
}

/// Whether a link leads to a site's front page, which the files taken from it don't make a downloaded work.
fn is_front_page(link: &str) -> bool {
    Url::parse(link.trim()).is_ok_and(|url| {
        matches!(url.scheme(), "http" | "https") && url.path() == "/" && url.query().is_none()
    })
}

/// Evaluates `urls` (capped at [`MAX_CHECK_URLS`]) against Tsundoku's History, Pending links, Download Queue, and
/// Torrents. Unmatched URLs have no status. `Downloaded` always takes precedence over `Queued`.
pub fn resolve_url_statuses(
    urls: &[String],
    history: &History,
    pending: Option<&PendingLinks>,
    queue: Option<&DownloadQueue>,
    torrents: Option<&Torrents>,
    followed: &HashSet<String>,
) -> PageCheck {
    let pending_list = pending.map(PendingLinks::list).unwrap_or_default();
    let queue_list = queue.map(DownloadQueue::items).unwrap_or_default();
    let torrents_list = torrents.map(Torrents::list).unwrap_or_default();
    let check = resolve_url_statuses_with_snapshots(
        urls,
        history,
        &pending_list,
        &queue_list,
        &torrents_list,
    );
    with_creators(check, urls, followed)
}

/// Adds which of the links are creators' pages, and who of them is followed.
fn with_creators(mut check: PageCheck, urls: &[String], followed: &HashSet<String>) -> PageCheck {
    for url in urls.iter().take(MAX_CHECK_URLS) {
        if let Some(creator) = listing::creator_of(url) {
            if followed.contains(&creator) {
                check.followed.insert(creator.clone());
            }
            check.creators.insert(url.clone(), creator);
        }
    }
    check
}

pub(crate) fn resolve_url_statuses_with_snapshots(
    urls: &[String],
    history: &History,
    pending: &[PendingLink],
    queue: &[QueueItem],
    torrents: &[Torrent],
) -> PageCheck {
    let mut seen_raw = HashSet::new();
    let mut candidates = Vec::new();
    let mut requested_site_ids = Vec::new();
    let mut candidate_hashes = HashSet::new();
    let mut candidate_hosts = HashSet::new();

    for raw in urls {
        if candidates.len() >= MAX_CHECK_URLS {
            break;
        }
        if raw.trim().is_empty() || !seen_raw.insert(raw.as_str()) {
            continue;
        }
        let Some(candidate) = Candidate::of(raw) else {
            continue;
        };
        for hash in &candidate.hashes {
            candidate_hashes.insert(hash.clone());
            requested_site_ids.push((torrents::SITE.to_owned(), hash.clone()));
        }
        requested_site_ids.extend(candidate.site_id.clone());
        candidate_hosts.extend(bare_host(raw));
        candidates.push(candidate);
    }
    if candidates.is_empty() {
        return PageCheck::default();
    }

    // Include hybrid sibling hashes so a magnet naming v1 still matches a finished v2 history record (and vice versa).
    for torrent in torrents {
        if let (Some(v1), Some(v2)) = (&torrent.v1_hash, &torrent.v2_hash) {
            let v1 = v1.to_ascii_lowercase();
            let v2 = v2.to_ascii_lowercase();
            if candidate_hashes.contains(&v1) || candidate_hashes.contains(&v2) {
                requested_site_ids.push((torrents::SITE.to_owned(), v1));
                requested_site_ids.push((torrents::SITE.to_owned(), v2));
            }
        }
    }

    let bare_hosts: Vec<String> = candidate_hosts.into_iter().collect();
    let full_url_scan = bare_hosts.len() > MAX_HOST_LIKE_CLAUSES;
    let file_links: Vec<FileLink> = candidates
        .iter()
        .filter_map(|candidate| candidate.file_link.clone())
        .collect();
    let history_matches = history
        .match_urls(&requested_site_ids, &file_links, &bare_hosts, full_url_scan)
        .unwrap_or_default();

    // Each way a link can name what's downloaded, with the site and ID the history knows it by.
    let mut downloaded_site_ids: HashMap<(String, String), (String, String)> = HashMap::new();
    let mut downloaded_hashes = HashSet::new();
    for (site, id) in history_matches.site_ids {
        if site == torrents::SITE {
            downloaded_hashes.insert(id.to_ascii_lowercase());
        } else {
            downloaded_site_ids.insert((site.clone(), id.clone()), (site, id));
        }
    }
    for torrent in torrents {
        if let (Some(v1), Some(v2)) = (&torrent.v1_hash, &torrent.v2_hash) {
            let v1 = v1.to_ascii_lowercase();
            let v2 = v2.to_ascii_lowercase();
            if downloaded_hashes.contains(&v1) || downloaded_hashes.contains(&v2) {
                downloaded_hashes.insert(v1);
                downloaded_hashes.insert(v2);
            }
        }
    }

    let mut files_by_fingerprint = HashMap::new();
    let mut files_by_address = HashMap::new();
    for file in history_matches.taken_files {
        let known_by = (file.site, file.video_id);
        if let Some(address) = file.link.address {
            files_by_address.insert(address, known_by.clone());
        }
        files_by_fingerprint.insert(file.link.fingerprint, known_by);
    }
    let mut downloaded_exact = HashMap::new();
    let mut downloaded_canonical = HashMap::new();
    for row in history_matches.urls {
        let known_by = (row.site, row.video_id);
        if let Some(pair) = extract_site_id(&row.url) {
            downloaded_site_ids.insert(pair, known_by.clone());
        }
        let page = Some(&row.url).filter(|url| !(row.from_browser && is_front_page(url)));
        for url in page.into_iter().chain(&row.thumbnail_url) {
            if let Some(exact) = normalize_exact_url(url) {
                downloaded_exact.insert(exact, known_by.clone());
            }
            if let Some(canonical) = normalize_canonical_url(url) {
                downloaded_canonical.insert(canonical, known_by.clone());
            }
        }
    }
    let file_of = |candidate: &Candidate| {
        let link = candidate.file_link.as_ref()?;
        files_by_fingerprint
            .get(&link.fingerprint)
            .or_else(|| files_by_address.get(link.address.as_ref()?))
    };
    let downloaded_as = |candidate: &Candidate| {
        candidate
            .site_id
            .as_ref()
            .and_then(|pair| downloaded_site_ids.get(pair))
            .or_else(|| file_of(candidate))
            .or_else(|| downloaded_exact.get(candidate.exact.as_ref()?))
            .or_else(|| downloaded_canonical.get(candidate.canonical.as_ref()?))
    };
    let known: Vec<(String, String)> = candidates
        .iter()
        .filter_map(|candidate| downloaded_as(candidate).cloned())
        .collect();
    let partly_taken = history.partly_taken(&known).unwrap_or_default();

    let mut queued = Queued::default();
    pending.iter().for_each(|item| queued.add_pending(item));
    queue.iter().for_each(|item| queued.add_download(item));
    torrents
        .iter()
        .for_each(|torrent| queued.add_torrent(torrent));

    let mut result = PageCheck::default();
    for candidate in candidates {
        let known_work = candidate.known_work();
        let known_by = downloaded_as(&candidate).cloned().or_else(|| {
            let hash = candidate
                .hashes
                .iter()
                .find(|hash| downloaded_hashes.contains(*hash))?;
            Some((torrents::SITE.to_owned(), hash.clone()))
        });
        let is_downloaded = known_by.is_some();
        let mark = match known_by.as_ref().and_then(|pair| partly_taken.get(pair)) {
            // The rest may be on its way.
            Some(partly) => std::iter::once(LinkMark {
                partly: Some(*partly),
                ..LinkMark::new(LinkState::Partly)
            })
            .chain(queued.mark_of(&candidate))
            .max_by_key(|mark| mark.state),
            None if is_downloaded => Some(LinkMark::new(LinkState::Downloaded)),
            None => queued.mark_of(&candidate),
        };
        let to_file = is_downloaded && file_of(&candidate).is_some();
        // Two files only their links' queries tell apart are two works.
        let told_by_query = candidate.file_link.as_ref().is_some_and(|link| {
            link.address.is_none() && (to_file || queued.file_links.contains_key(&link.fingerprint))
        });
        let work = known_work.or_else(|| {
            mark?;
            if told_by_query {
                candidate.exact
            } else {
                candidate.canonical.or(candidate.exact)
            }
        });
        if let Some(work) = work {
            result.works.insert(candidate.raw.clone(), work);
        }
        if let Some(known_by) = known_by {
            result.known_by.insert(candidate.raw.clone(), known_by);
        }
        if to_file {
            result.to_files.insert(candidate.raw.clone());
        }
        if let Some(mark) = mark {
            let status = if is_downloaded {
                UrlStatus::Downloaded
            } else {
                UrlStatus::Queued
            };
            result.statuses.insert(candidate.raw.clone(), status);
            result.marks.insert(candidate.raw, mark);
        }
    }
    result
}

fn parse_normalized_http(url: &str, strip_query: bool) -> Option<Url> {
    let mut parsed = Url::parse(url.trim()).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let _ = parsed.set_scheme("https");
    let _ = parsed.set_port(None);
    parsed.set_fragment(None);
    if strip_query {
        parsed.set_query(None);
    }
    if let Some(host) = parsed.host_str().map(strip_host_prefix) {
        let _ = parsed.set_host(Some(&host));
    }
    let path = parsed.path().to_owned();
    if path.len() > 1 && path.ends_with('/') {
        let trimmed = path.trim_end_matches('/');
        parsed.set_path(if trimmed.is_empty() { "/" } else { trimmed });
    }
    Some(parsed)
}

fn bare_host(url: &str) -> Option<String> {
    let parsed = Url::parse(url.trim()).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    parsed.host_str().map(strip_host_prefix)
}

fn strip_host_prefix(host: &str) -> String {
    let lower = host.to_ascii_lowercase();
    for prefix in ["www.", "m.", "mobile."] {
        if let Some(rest) = lower.strip_prefix(prefix)
            && rest.contains('.')
        {
            return rest.to_owned();
        }
    }
    lower
}

fn strip_two_letter_lang<'a>(segments: &'a [&'a str]) -> &'a [&'a str] {
    match segments {
        [lang, rest @ ..] if lang.len() == 2 && lang.bytes().all(|b| b.is_ascii_alphabetic()) => {
            rest
        }
        _ => segments,
    }
}

fn query_param(url: &Url, key: &str) -> Option<String> {
    url.query_pairs()
        .find(|(name, value)| name == key && !value.trim().is_empty())
        .map(|(_, value)| value.trim().to_owned())
}

fn extract_booru_query_id(url: &Url, segments: &[&str], site: &str) -> Option<(String, String)> {
    if segments != ["index.php"] {
        return None;
    }
    if query_param(url, "page").as_deref() != Some("post")
        || query_param(url, "s").as_deref() != Some("view")
    {
        return None;
    }
    let id = query_param(url, "id").filter(|id| is_digits(id))?;
    Some((site.to_owned(), id))
}

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn is_alnum(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

fn is_slug(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

fn is_youtube_id(text: &str) -> bool {
    (6..=32).contains(&text.len()) && is_slug(text)
}

fn is_bilibili_id(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    (lower.starts_with("bv") && lower.len() > 2 && is_alnum(&lower[2..]))
        || (lower.starts_with("av") && is_digits(&lower[2..]))
}

fn is_niconico_id(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    (lower.starts_with("sm") || lower.starts_with("nm") || lower.starts_with("so"))
        && is_digits(&lower[2..])
}

#[cfg(test)]
pub(super) mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::database::Database;
    use crate::downloads::{DirectFile, DownloadProgress, DownloadStage, FolderFrom};
    use crate::history::{NewDownload, SavedFile};
    use crate::metadata::{DirectDetails, FileContents, PostContents, PostFile};
    use crate::presets::built_in_presets;
    use crate::preview::VideoPreview;
    use crate::rules::DownloadKind;

    pub(crate) fn sample_video(site: &str, video_id: &str, url: &str) -> VideoInfo {
        VideoInfo {
            site: site.to_owned(),
            site_name: site.to_owned(),
            video_id: video_id.to_owned(),
            url: url.to_owned(),
            title: "Sample".to_owned(),
            uploader: None,
            account: None,
            duration_seconds: None,
            upload_date: None,
            thumbnail_url: None,
            best_height: None,
            post: None,
            files: None,
            post_files: Vec::new(),
            shared_files: Vec::new(),
            playlist: None,
            tags: Vec::new(),
            pixiv: None,
            fanbox: None,
            links: Vec::new(),
            trackers: Vec::new(),
            direct: None,
            checksum: None,
        }
    }

    pub(crate) fn sample_pending(id: i64, link: &str) -> PendingLink {
        PendingLink {
            id,
            link: link.to_owned(),
            state: PendingState::Waiting,
            preview: None,
            error: None,
            preset_id: None,
            folder: None,
            rule_id: None,
            start_when_read: false,
            added_at: 2,
            caught: false,
            from_file: false,
            from_page: false,
            hold: None,
            listing: None,
            creator: None,
            creator_picture: None,
            saved_listing: None,
            custom_name: None,
            prefetch_state: None,
            prefetch_error: None,
            load_more_state: None,
            load_more_error: None,
            package_id: None,
            cookie_source: None,
            removed_before: false,
            mirrors: Vec::new(),
            followed_link: None,
        }
    }

    pub(crate) fn sample_queue_item(id: i64, video: VideoInfo) -> QueueItem {
        QueueItem {
            id,
            video,
            preset: Some(built_in_presets()[0].clone()),
            folder: "out".to_owned(),
            folder_chosen: false,
            rule_id: None,
            folder_from: Some(FolderFrom::DownloadFolder),
            source: None,
            file_name: None,
            custom_name: None,
            original_title: None,
            move_when_done: None,
            state: QueueState::Waiting,
            overwrite: false,
            added_at: 2,
            result: None,
            error: None,
            progress: None,
            hold: None,
            recovery: Default::default(),
            caught_links: Vec::new(),
            unpack_files: None,
            password: None,
            archive_password: None,
            direct: None,
            previous_download: None,
            package_id: None,
            cookie_source: None,
            mirrors: Vec::new(),
            clip_range: None,
            exact_cut: false,
        }
    }

    pub(crate) fn sample_torrent(id: i64, state: TorrentState) -> Torrent {
        Torrent {
            id,
            info_hash: None,
            v1_hash: None,
            v2_hash: None,
            link: None,
            magnet_link: None,
            name: None,
            custom_name: None,
            state,
            problem: None,
            reading_since: None,
            video: None,
            destination: None,
            folder: None,
            rule_id: None,
            download_folder: None,
            trackers: Vec::new(),
            progress: None,
            hold: None,
            added_at: 1,
            finished_at: None,
            last_download: None,
            start_when_read: false,
            unpacking: false,
            unpack_problem: None,
            files_changed: None,
            move_to: None,
            moved: None,
            extracted_to: None,
            archives_cleaned: false,
            copied: false,
        }
    }

    #[test]
    fn extracts_site_ids_and_rejects_non_post_urls() {
        assert_eq!(
            extract_site_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42s"),
            Some(("youtube".to_owned(), "dQw4w9WgXcQ".to_owned()))
        );
        assert_eq!(
            extract_site_id("https://youtu.be/dQw4w9WgXcQ?si=share"),
            Some(("youtube".to_owned(), "dQw4w9WgXcQ".to_owned()))
        );
        assert_eq!(
            extract_site_id("https://youtube.com/shorts/abcDEF12345"),
            Some(("youtube".to_owned(), "abcDEF12345".to_owned()))
        );
        assert_eq!(
            extract_site_id("https://twitter.com/user/status/123456789012345?s=20"),
            Some(("twitter".to_owned(), "123456789012345".to_owned()))
        );
        assert_eq!(
            extract_site_id("https://mobile.x.com/i/web/status/99887766/photo/1"),
            Some(("twitter".to_owned(), "99887766".to_owned()))
        );
        assert_eq!(
            extract_site_id("https://www.instagram.com/reel/DfH-Y3JugI4/?igsh=xyz"),
            Some(("instagram".to_owned(), "DfH-Y3JugI4".to_owned()))
        );
        assert_eq!(
            extract_site_id("https://www.pixiv.net/en/artworks/112233445"),
            Some(("pixiv".to_owned(), "112233445".to_owned()))
        );
        assert_eq!(
            extract_site_id("https://www.pixiv.net/novel/show.php?id=998877"),
            Some(("pixiv-novel".to_owned(), "998877".to_owned()))
        );
        assert_eq!(
            extract_site_id("https://creator.fanbox.cc/posts/7654321"),
            Some(("fanbox".to_owned(), "7654321".to_owned()))
        );
        assert_eq!(
            extract_site_id("https://www.patreon.com/posts/release-pack-44556677"),
            Some(("patreon".to_owned(), "44556677".to_owned()))
        );
        assert_eq!(
            extract_site_id("https://www.reddit.com/r/rust/comments/1a2B3c/title_here/"),
            Some(("reddit".to_owned(), "1a2b3c".to_owned()))
        );
        assert_eq!(
            extract_site_id("https://danbooru.donmai.us/posts/800001?q=tag"),
            Some(("danbooru".to_owned(), "800001".to_owned()))
        );
        assert_eq!(
            extract_site_id("https://gelbooru.com/index.php?page=post&s=view&id=900001"),
            Some(("gelbooru".to_owned(), "900001".to_owned()))
        );
        assert_eq!(
            extract_site_id("https://e621.net/posts/500001"),
            Some(("e621".to_owned(), "500001".to_owned()))
        );
        assert_eq!(
            extract_site_id("https://www.tiktok.com/@creator/video/7123456789012345678"),
            Some(("tiktok".to_owned(), "7123456789012345678".to_owned()))
        );
        assert_eq!(
            extract_site_id("https://www.bilibili.com/video/BV1xx411c7mD?p=1"),
            Some(("bilibili".to_owned(), "BV1xx411c7mD".to_owned()))
        );
        assert_eq!(
            extract_site_id("https://www.nicovideo.jp/watch/sm9"),
            Some(("niconico".to_owned(), "sm9".to_owned()))
        );
        assert_eq!(
            extract_site_id("https://bsky.app/profile/alice.bsky.social/post/3kabc123"),
            Some(("bluesky".to_owned(), "3kabc123".to_owned()))
        );
        assert_eq!(
            extract_site_id("https://wallhaven.cc/w/x8v9z1"),
            Some(("wallhaven".to_owned(), "x8v9z1".to_owned()))
        );
        assert_eq!(
            extract_site_id("https://artist.tumblr.com/post/123456789/slug"),
            Some(("tumblr".to_owned(), "123456789".to_owned()))
        );

        // Non-post pages must return None.
        assert_eq!(extract_site_id("https://www.youtube.com/"), None);
        assert_eq!(extract_site_id("https://www.youtube.com/@channel"), None);
        assert_eq!(extract_site_id("https://x.com/home"), None);
        assert_eq!(
            extract_site_id("https://gelbooru.com/index.php?page=post&s=list"),
            None
        );
    }

    #[test]
    fn canonical_url_guards_prevent_query_false_positives() {
        assert_eq!(
            normalize_canonical_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
            None
        );
        assert_eq!(
            normalize_canonical_url("https://example.com/download.php?file=other.zip"),
            None
        );
        assert_eq!(normalize_canonical_url("https://example.com/"), None);
        assert_eq!(
            normalize_canonical_url("http://cdn.example.com/files/pack.zip?token=one#frag"),
            Some("https://cdn.example.com/files/pack.zip".to_owned())
        );
        assert_eq!(
            normalize_canonical_url("https://cdn.example.com/files/pack.zip?token=two"),
            Some("https://cdn.example.com/files/pack.zip".to_owned())
        );
    }

    #[test]
    fn resolves_downloaded_and_queued_urls_with_precedence() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Database::open_in_memory().unwrap());
        let history = History::new(Arc::clone(&db), dir.path().join("archive.txt")).unwrap();

        let mut yt = sample_video(
            "youtube",
            "dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        );
        yt.thumbnail_url =
            Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/maxresdefault.jpg?sqp=1".to_owned());
        history
            .record(
                &yt,
                &NewDownload {
                    preset: "Best".to_owned(),
                    file_path: dir.path().join("yt.mp4").display().to_string(),
                    files: Vec::new(),
                    file_size: Some(100),
                    format: Some("1080p".to_owned()),
                    downloaded_at: 10,
                    origin: Default::default(),
                    kind: DownloadKind::Video,
                    share_paths: Vec::new(),
                    rule_details: Default::default(),
                },
            )
            .unwrap();

        let hybrid_v1 = "e4f19cf636409b72571766c2ae89c98fc21a109d";
        let hybrid_v2 = "9a8b7c6d5e4f30211203f4e5d6c7b8a99a8b7c6d5e4f30211203f4e5d6c7b8a9";
        let torrent_hist = sample_video(
            torrents::SITE,
            hybrid_v1,
            &format!("magnet:?xt=urn:btih:{hybrid_v1}"),
        );
        history
            .record(
                &torrent_hist,
                &NewDownload {
                    preset: String::new(),
                    file_path: dir.path().join("iso.bin").display().to_string(),
                    files: Vec::new(),
                    file_size: Some(500),
                    format: None,
                    downloaded_at: 20,
                    origin: Default::default(),
                    kind: DownloadKind::File,
                    share_paths: Vec::new(),
                    rule_details: Default::default(),
                },
            )
            .unwrap();

        // Direct CDN file in History with an old query token.
        let direct_hist = VideoInfo {
            files: Some(FileContents {
                count: 1,
                bytes: 10,
            }),
            direct: Some(DirectDetails {
                from_browser: false,
                page: None,
                size_unknown: false,
                store_id: None,
                ..DirectDetails::default()
            }),
            ..sample_video(
                "example.com",
                "abc123",
                "https://cdn.example.com/release/archive.7z?token=old",
            )
        };
        history
            .record(
                &direct_hist,
                &NewDownload {
                    preset: String::new(),
                    file_path: dir.path().join("archive.7z").display().to_string(),
                    files: Vec::new(),
                    file_size: Some(10),
                    format: None,
                    downloaded_at: 30,
                    origin: Default::default(),
                    kind: DownloadKind::File,
                    share_paths: Vec::new(),
                    rule_details: Default::default(),
                },
            )
            .unwrap();

        let pending = vec![
            // Same YouTube ID already in History: History must win as Downloaded.
            PendingLink {
                state: PendingState::Ready,
                preview: Some(VideoPreview {
                    video: yt.clone(),
                    last_download: None,
                    in_queue: false,
                    missing_js_runtime: false,
                    mirrors: Vec::new(),
                }),
                ..sample_pending(1, "https://youtu.be/dQw4w9WgXcQ")
            },
            // Unread X link in Pending: Queued.
            sample_pending(2, "https://x.com/someone/status/999000111"),
        ];

        let queue = vec![
            QueueItem {
                state: QueueState::Running,
                direct: Some(DirectFile {
                    download_url: "https://files.example.org/pack.zip?sig=one".to_owned(),
                    file_name: "pack.zip".to_owned(),
                    expected_size: None,
                    browser: None,
                    store_id: None,
                    followed_link: None,
                }),
                ..sample_queue_item(
                    1,
                    sample_video("pixiv", "778899", "https://www.pixiv.net/artworks/778899"),
                )
            },
            // Done queue item must NOT be marked Queued if not in History.
            QueueItem {
                state: QueueState::Done,
                ..sample_queue_item(
                    2,
                    sample_video("pixiv", "111222", "https://www.pixiv.net/artworks/111222"),
                )
            },
        ];

        let active_hash = "0f3cba1e5e2f7a3ed6b8a2f1b0f4c9d6e5a4b3c2";
        let torrents = vec![
            // Finished hybrid torrent matching History v1 hash (lets v2 magnet match too).
            Torrent {
                v1_hash: Some(hybrid_v1.to_owned()),
                v2_hash: Some(hybrid_v2.to_owned()),
                info_hash: Some(hybrid_v1.to_owned()),
                ..sample_torrent(1, TorrentState::Seeding)
            },
            // Active downloading torrent.
            Torrent {
                v1_hash: Some(active_hash.to_owned()),
                info_hash: Some(active_hash.to_owned()),
                link: Some(format!("magnet:?xt=urn:btih:{active_hash}")),
                ..sample_torrent(2, TorrentState::Downloading)
            },
        ];

        let query = vec![
            "https://youtu.be/dQw4w9WgXcQ".to_owned(),
            "https://www.youtube.com/watch?v=OTHERVIDEO1".to_owned(),
            "https://i.ytimg.com/vi/dQw4w9WgXcQ/maxresdefault.jpg?sqp=2".to_owned(),
            "https://cdn.example.com/release/archive.7z?token=new".to_owned(),
            "https://example.com/download.php?file=unmatched.zip".to_owned(),
            "https://twitter.com/anyone/status/999000111".to_owned(),
            "https://www.pixiv.net/en/artworks/778899".to_owned(),
            "https://www.pixiv.net/en/artworks/111222".to_owned(),
            "https://files.example.org/pack.zip?sig=two".to_owned(),
            format!("magnet:?xt=urn:btmh:1220{hybrid_v2}"),
            // Base32 form of `0f3cba1e5e2f7a3ed6b8a2f1b0f4c9d6e5a4b3c2`
            "magnet:?xt=urn:btih:B46LUHS6F55D5VVYULY3B5GJ23S2JM6C".to_owned(),
        ];

        let check =
            resolve_url_statuses_with_snapshots(&query, &history, &pending, &queue, &torrents);
        let statuses = &check.statuses;
        assert_eq!(
            statuses.get("https://youtu.be/dQw4w9WgXcQ"),
            Some(&UrlStatus::Downloaded)
        );
        assert_eq!(
            statuses.get("https://www.youtube.com/watch?v=OTHERVIDEO1"),
            None
        );
        assert_eq!(
            statuses.get("https://i.ytimg.com/vi/dQw4w9WgXcQ/maxresdefault.jpg?sqp=2"),
            Some(&UrlStatus::Downloaded)
        );
        assert_eq!(
            statuses.get("https://cdn.example.com/release/archive.7z?token=new"),
            Some(&UrlStatus::Downloaded)
        );
        assert_eq!(
            statuses.get("https://example.com/download.php?file=unmatched.zip"),
            None
        );
        assert_eq!(
            statuses.get("https://twitter.com/anyone/status/999000111"),
            Some(&UrlStatus::Queued)
        );
        assert_eq!(
            statuses.get("https://www.pixiv.net/en/artworks/778899"),
            Some(&UrlStatus::Queued)
        );
        assert_eq!(
            statuses.get("https://www.pixiv.net/en/artworks/111222"),
            None
        );
        assert_eq!(
            statuses.get("https://files.example.org/pack.zip?sig=two"),
            Some(&UrlStatus::Queued)
        );
        assert_eq!(
            statuses.get(&format!("magnet:?xt=urn:btmh:1220{hybrid_v2}")),
            Some(&UrlStatus::Downloaded)
        );
        assert_eq!(
            statuses.get("magnet:?xt=urn:btih:B46LUHS6F55D5VVYULY3B5GJ23S2JM6C"),
            Some(&UrlStatus::Queued)
        );

        // One work has one name, whatever its address, in Tsundoku or not.
        let work = |url: &str| check.works.get(url).map(String::as_str);
        assert_eq!(
            work("https://youtu.be/dQw4w9WgXcQ"),
            Some("youtube:dQw4w9WgXcQ")
        );
        assert_eq!(
            work("https://www.pixiv.net/en/artworks/111222"),
            Some("pixiv:111222")
        );
        assert_eq!(
            work("https://cdn.example.com/release/archive.7z?token=new"),
            Some("https://cdn.example.com/release/archive.7z")
        );
        assert_eq!(
            work("https://example.com/download.php?file=unmatched.zip"),
            None
        );
    }

    #[test]
    fn a_browser_files_own_link_is_known_on_its_page() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Database::open_in_memory().unwrap());
        let history = History::new(Arc::clone(&db), dir.path().join("archive.txt")).unwrap();
        let from = |id: &str, page: &str| VideoInfo {
            direct: Some(DirectDetails {
                from_browser: true,
                page: Some(page.to_owned()),
                ..DirectDetails::default()
            }),
            ..sample_video("example.com", id, page)
        };
        let record = |id: &str, page: &str, link: &str| {
            let download = history
                .record(
                    &from(id, page),
                    &NewDownload {
                        preset: String::new(),
                        file_path: dir.path().join(id).display().to_string(),
                        files: Vec::new(),
                        file_size: None,
                        format: None,
                        downloaded_at: 1,
                        origin: crate::history::HistoryOrigin::Browser,
                        kind: DownloadKind::File,
                        share_paths: Vec::new(),
                        rule_details: Default::default(),
                    },
                )
                .unwrap();
            history.keep_file_link(download, link).unwrap();
            // Downloaded again from the same link: it's kept once.
            history.keep_file_link(download, link).unwrap();
        };
        let page = "https://example.com/mods/1";
        record("a", page, "https://example.com/get/Brushes.zip?token=one");
        record("b", page, "https://example.com/attachment?id=5");
        record("c", "https://example.com/", "https://example.com/Notes.pdf");

        let taken = |id: i64, state: QueueState, page: &str, link: &str, led_to: &str| QueueItem {
            state,
            direct: Some(DirectFile {
                download_url: led_to.to_owned(),
                file_name: "file.bin".to_owned(),
                expected_size: None,
                browser: Some("Zen".to_owned()),
                store_id: None,
                followed_link: Some(link.to_owned()),
            }),
            ..sample_queue_item(id, from(&format!("q{id}"), page))
        };
        let queue = [
            taken(
                1,
                QueueState::Running,
                "https://www.example.org/",
                "https://example.org/out/7",
                "https://cdn.example.net/a1b2?sig=x",
            ),
            taken(
                2,
                QueueState::Waiting,
                "https://example.org/files",
                "https://example.org/attachment?id=8",
                "https://cdn.example.net/c3d4?sig=y",
            ),
        ];
        let pending = [PendingLink {
            followed_link: Some("https://example.org/out/9".to_owned()),
            ..sample_pending(1, "https://cdn.example.net/e5f6?sig=z")
        }];

        let links = [
            (
                "https://example.com/get/Brushes.zip?token=two",
                Some(LinkState::Downloaded),
            ),
            (
                "http://www.example.com/attachment?id=5#top",
                Some(LinkState::Downloaded),
            ),
            ("https://example.com/attachment?id=6", None),
            ("https://example.com/Notes.pdf", Some(LinkState::Downloaded)),
            (page, Some(LinkState::Downloaded)),
            ("https://example.com/", None),
            ("https://example.org/out/7", Some(LinkState::Downloading)),
            (
                "https://cdn.example.net/a1b2?sig=x",
                Some(LinkState::Downloading),
            ),
            (
                "https://example.org/attachment?id=8",
                Some(LinkState::Pending),
            ),
            ("https://example.org/attachment?id=9", None),
            ("https://example.org/files", Some(LinkState::Pending)),
            ("https://example.org/", None),
            ("https://example.org/out/9", Some(LinkState::Pending)),
        ];
        let asked: Vec<String> = links.iter().map(|(link, _)| (*link).to_owned()).collect();
        let check = resolve_url_statuses_with_snapshots(&asked, &history, &pending, &queue, &[]);
        for (link, expected) in links {
            assert_eq!(
                check.marks.get(link).map(|mark| mark.state),
                expected,
                "{link}"
            );
        }
        assert!(
            check
                .to_files
                .contains("https://example.com/get/Brushes.zip?token=two")
        );
        assert!(!check.to_files.contains(page));
        assert_eq!(
            check
                .works
                .get("http://www.example.com/attachment?id=5#top")
                .map(String::as_str),
            Some("https://example.com/attachment?id=5"),
            "another attachment is another work"
        );
        let kept: String = db
            .lock()
            .query_row(
                "SELECT group_concat(coalesce(address, '') || fingerprint) FROM file_links",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!kept.contains("token") && !kept.contains("id=5"), "{kept}");
    }

    #[test]
    fn says_what_is_happening_to_each_link() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Database::open_in_memory().unwrap());
        let history = History::new(Arc::clone(&db), dir.path().join("archive.txt")).unwrap();
        let link = |id: u32| format!("https://www.pixiv.net/en/artworks/{id}");
        let video = |id: u32| sample_video("pixiv", &id.to_string(), &link(id));

        let pending = [
            (1, PendingState::Ready),
            (2, PendingState::NeedsPicking),
            (3, PendingState::Failed),
            (4, PendingState::NeedsPassword),
            // Sent again while it downloads: the download wins.
            (12, PendingState::Ready),
        ]
        .map(|(id, state)| PendingLink {
            state,
            ..sample_pending(i64::from(id), &link(id))
        });
        let queue = [
            (10, QueueState::Waiting, None, None),
            (11, QueueState::Running, None, None),
            (12, QueueState::Running, None, Some(0.25)),
            (13, QueueState::Stopped, None, Some(0.5)),
            (14, QueueState::Failed, None, None),
            (15, QueueState::Waiting, Some(Hold::PixivWarning), None),
            // Done, and since removed from History: it isn't in Tsundoku any more.
            (16, QueueState::Done, None, None),
        ]
        .map(|(id, state, hold, fraction)| QueueItem {
            state,
            hold,
            progress: fraction.map(|fraction| DownloadProgress {
                fraction: Some(fraction),
                ..DownloadProgress::at(DownloadStage::Downloading)
            }),
            ..sample_queue_item(i64::from(id), video(id))
        });
        let hash = |digit: char| digit.to_string().repeat(40);
        let magnet = |digit: char| format!("magnet:?xt=urn:btih:{}", hash(digit));
        let torrents = [
            ('a', TorrentState::Ready),
            ('b', TorrentState::Downloading),
            ('c', TorrentState::Stopped),
            ('d', TorrentState::NeedsAttention),
            ('e', TorrentState::Seeding),
        ]
        .map(|(digit, state)| Torrent {
            v1_hash: Some(hash(digit)),
            ..sample_torrent(1, state)
        });

        let query: Vec<String> = (1..=20)
            .map(link)
            .chain("abcde".chars().map(magnet))
            .collect();
        let check =
            resolve_url_statuses_with_snapshots(&query, &history, &pending, &queue, &torrents);
        let mark = |url: String| {
            check
                .marks
                .get(&url)
                .map(|mark| (mark.state, mark.progress))
        };

        for id in [1, 2, 10] {
            assert_eq!(mark(link(id)), Some((LinkState::Pending, None)), "{id}");
        }
        for id in [3, 4, 13, 14, 15] {
            assert_eq!(mark(link(id)), Some((LinkState::NeedsYou, None)), "{id}");
        }
        assert_eq!(mark(link(11)), Some((LinkState::Downloading, None)));
        assert_eq!(mark(link(12)), Some((LinkState::Downloading, Some(0.25))));
        assert_eq!(mark(link(16)), None);
        assert_eq!(mark(link(20)), None);
        assert_eq!(mark(magnet('a')), Some((LinkState::Pending, None)));
        assert_eq!(mark(magnet('b')), Some((LinkState::Downloading, None)));
        assert_eq!(mark(magnet('c')), Some((LinkState::NeedsYou, None)));
        assert_eq!(mark(magnet('d')), Some((LinkState::NeedsYou, None)));
        assert_eq!(mark(magnet('e')), None);

        // A post in part, the rest of another on its way, and a third whole.
        let post = |id: u32, picked: &[u32]| VideoInfo {
            post: Some(PostContents {
                images: 3,
                videos: 0,
                others: 0,
            }),
            post_files: (1..=3)
                .map(|number| PostFile {
                    number,
                    video: false,
                    thumbnail_url: None,
                    picked: picked.contains(&number),
                    name: None,
                    size: None,
                })
                .collect(),
            ..video(id)
        };
        for (id, picked) in [(17, vec![1]), (12, vec![1, 2]), (18, vec![1, 2, 3])] {
            let files: Vec<SavedFile> = picked
                .iter()
                .map(|number| SavedFile {
                    path: format!("{id} {number}.jpg"),
                    size: Some(1),
                })
                .collect();
            history
                .record(
                    &post(id, &picked),
                    &NewDownload {
                        preset: String::new(),
                        file_path: files[0].path.clone(),
                        files,
                        file_size: None,
                        format: None,
                        downloaded_at: 1,
                        origin: Default::default(),
                        kind: DownloadKind::Post,
                        share_paths: Vec::new(),
                        rule_details: Default::default(),
                    },
                )
                .unwrap();
        }
        let posts =
            resolve_url_statuses_with_snapshots(&query, &history, &pending, &queue, &torrents);
        let partly = posts.marks[&link(17)];
        assert_eq!(
            serde_json::json!(partly),
            serde_json::json!({ "state": "partly", "taken": 1, "total": 3 })
        );
        assert_eq!(posts.statuses[&link(17)], UrlStatus::Downloaded);
        assert_eq!(posts.marks[&link(12)].state, LinkState::Downloading);
        assert_eq!(posts.marks[&link(18)].state, LinkState::Downloaded);

        // Every one of them keeps the two states Custom CSS knows.
        assert_eq!(check.statuses.len(), check.marks.len());
        assert!(
            check
                .statuses
                .values()
                .all(|status| *status == UrlStatus::Queued)
        );
    }

    #[test]
    fn says_which_links_are_creators_and_who_is_followed() {
        let followed = HashSet::from(["https://www.pixiv.net/users/11/artworks".to_owned()]);
        let urls = [
            "https://www.pixiv.net/en/users/11",
            "https://www.pixiv.net/users/12",
            "https://www.pixiv.net/artworks/778899",
        ]
        .map(str::to_owned);
        let check = with_creators(PageCheck::default(), &urls, &followed);
        assert_eq!(check.creators.len(), 2);
        assert_eq!(
            check.creators[&urls[0]],
            "https://www.pixiv.net/users/11/artworks"
        );
        assert_eq!(check.followed, followed);
    }
}
