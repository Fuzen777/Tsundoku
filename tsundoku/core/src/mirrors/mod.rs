//! Mirror pages and mirror identity across file hosts:
//! - Aggregator pages (MultiUp, mirrored.to) keep every listed mirror (URL, host name, dead flag) alongside the
//!   aggregator page URL and any short link URL instead of discarding non-winning mirrors.
//! - Cross-host file identity matching folds separate links sharing non-generic filename + exact non-zero byte size,
//!   identical host-provided checksum/hash, or matching multi-file shared folder lists.
//! - Same-batch context cues associate links whose URL slugs share the same non-generic filename with extension even
//!   when one link fails before returning a byte size.

mod mirrored;
mod multiup;

use std::path::Path;
use std::sync::{PoisonError, RwLock};

use reqwest::Url;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::cancel::CancelToken;
use crate::downloads::DownloadError;
use crate::hosts::{self, Host};
use crate::metadata::{PreviewError, VideoInfo, normalize_link};
use crate::sites;

/// The hosts Tsundoku reads itself, in the order a mirror is taken from them: those that give a checksum or answer at
/// once, then those with a check, a countdown or a wait between downloads.
const PREFERRED: [Host; 16] = [
    Host::GoogleDrive,
    Host::Dropbox,
    Host::OneDrive,
    Host::PCloud,
    Host::Box,
    Host::YandexDisk,
    Host::Mega,
    Host::Icedrive,
    Host::FilesFm,
    Host::SwissTransfer,
    Host::WeTransfer,
    Host::TransferNow,
    Host::Filemail,
    Host::UploadEe,
    Host::MediaFire,
    Host::OneFichier,
];

/// Sites the tools read a file from (gallery-dl), after Tsundoku's own hosts.
const TOOL_HOSTS: [&str; 2] = ["gofile.io", "pixeldrain.com"];

/// Settings → Downloads → Preferred Hosts as the app last set it (`prefer_hosts`): the hosts' domains, the first one
/// taken first, before `PREFERRED`.
static PREFERRED_BY_USER: RwLock<Vec<String>> = RwLock::new(Vec::new());

/// A host a mirror can be on, to pick in Settings → Downloads → Preferred Hosts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MirrorHost {
    /// Its main domain ("mediafire.com"), which `DownloadSettings::preferred_mirror_hosts` keeps.
    pub domain: String,
    pub name: String,
}

/// Query parameters that are ephemeral/sensitive and dropped when computing a mirror's canonical dedup key.
const VOLATILE_QUERY_KEYS: [&str; 12] = [
    "pass",
    "password",
    "pwd",
    "passwd",
    "token",
    "auth",
    "secret",
    "sig",
    "signature",
    "expires",
    "dl",
    "usp",
];

/// Query parameters holding link passwords or secrets, stripped even from stored mirror URLs.
const PASSWORD_QUERY_KEYS: [&str; 7] = [
    "pass", "password", "pwd", "passwd", "token", "auth", "secret",
];

/// Generic placeholder file stems that must never trigger cross-host or batch-slug folding.
const GENERIC_STEMS: [&str; 19] = [
    "file",
    "download",
    "video",
    "audio",
    "image",
    "archive",
    "untitled",
    "index",
    "attachment",
    "document",
    "media",
    "data",
    "output",
    "temp",
    "tmp",
    "folder",
    "files",
    "item",
    "pack",
];

/// Extensions that represent web pages rather than downloadable file names in URL slugs.
const WEB_PAGE_EXTENSIONS: [&str; 6] = ["html", "htm", "php", "asp", "aspx", "jsp"];

/// Current state of a mirror candidate attached to a Pending link or Queue item.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum MirrorStatus {
    Ready,
    #[default]
    Untried,
    NeedsAccount,
    Dead,
    Failed,
}

/// Whether an attached mirror entry is a downloadable mirror host, an aggregator page, or a short link.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum MirrorKind {
    #[default]
    Mirror,
    Aggregator,
    ShortLink,
}

/// One known mirror or alias attached to a Pending link or Queue item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MirrorEntry {
    pub url: String,
    pub host_name: String,
    pub status: MirrorStatus,
    #[serde(default)]
    pub kind: MirrorKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub site: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub video_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub checksum: Option<String>,
}

/// Where an incoming duplicate mirror was folded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum FoldTarget {
    Pending,
    Queue,
}

/// Emitted when an added link folds into an existing Pending or Downloads item as an alternate mirror.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FoldedMirror {
    pub title: String,
    pub host_name: String,
    pub target: FoldTarget,
    #[ts(type = "number")]
    pub target_id: i64,
}

/// Full result of resolving a mirror aggregator page (MultiUp, Mirrored.to).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedMirrors {
    pub site_name: String,
    pub aggregator_url: String,
    pub mirrors: Vec<MirrorEntry>,
}

/// A mirror page's site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MirrorSite {
    MultiUp,
    MirroredTo,
}

impl MirrorSite {
    fn of(link: &str) -> Option<Self> {
        let host = sites::host(link)?;
        [Self::MultiUp, Self::MirroredTo].into_iter().find(|site| {
            site.domains()
                .iter()
                .any(|domain| sites::on_domain(&host, domain))
        })
    }

    fn name(self) -> &'static str {
        match self {
            Self::MultiUp => "MultiUp",
            Self::MirroredTo => "Mirrored.to",
        }
    }

    fn domains(self) -> &'static [&'static str] {
        match self {
            Self::MultiUp => &["multiup.io", "multiup.org"],
            Self::MirroredTo => &["mirrored.to", "mir.cr"],
        }
    }
}

/// A mirror on a page: the link to the file on its host, the host's name as the page gives it, and whether the page
/// found the file gone from it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Mirror {
    link: String,
    host_name: String,
    dead: bool,
}

/// Normalizes a mirror URL for deduplication and alias lookup:
/// normalizes scheme/tracking, strips user:pass credentials, lowercases host without `www.`, trims non-root trailing
/// slashes, drops `#fragment`, and removes ephemeral/sensitive query params while keeping identity params sorted.
pub fn canonical_mirror_url(url: &str) -> String {
    let trimmed = url.trim();
    let normalized = normalize_link(trimmed).unwrap_or_else(|| trimmed.to_owned());
    let Ok(mut parsed) = Url::parse(&normalized) else {
        return normalized.split('#').next().unwrap_or("").to_owned();
    };
    let _ = parsed.set_username("");
    let _ = parsed.set_password(None);
    parsed.set_fragment(None);
    if let Some(host) = parsed.host_str() {
        let lower = host.to_ascii_lowercase();
        let stripped = lower.strip_prefix("www.").unwrap_or(&lower).to_owned();
        if stripped != host {
            let _ = parsed.set_host(Some(&stripped));
        }
    }
    let path = parsed.path().to_owned();
    if path.len() > 1 && path.ends_with('/') {
        let trimmed_path = path.trim_end_matches('/');
        parsed.set_path(if trimmed_path.is_empty() {
            "/"
        } else {
            trimmed_path
        });
    }
    let mut kept_pairs: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(key, _)| {
            let lower = key.to_ascii_lowercase();
            !VOLATILE_QUERY_KEYS.contains(&lower.as_str()) && !lower.starts_with("x-amz-")
        })
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    if kept_pairs.is_empty() {
        parsed.set_query(None);
    } else {
        kept_pairs.sort();
        let mut pairs = parsed.query_pairs_mut();
        pairs.clear();
        for (key, value) in &kept_pairs {
            pairs.append_pair(key, value);
        }
    }
    parsed.to_string()
}

/// Strips authority credentials and password query parameters from a URL while preserving everything needed to
/// download the file (including MEGA's `#key` fragment).
pub fn sanitize_url_for_storage(url: &str) -> String {
    let trimmed = url.trim();
    let Ok(mut parsed) = Url::parse(trimmed) else {
        return trimmed.to_owned();
    };
    let mut changed = false;
    if !parsed.username().is_empty() {
        let _ = parsed.set_username("");
        changed = true;
    }
    if parsed.password().is_some() {
        let _ = parsed.set_password(None);
        changed = true;
    }
    let raw_pairs: Vec<(String, String)> = parsed
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    let filtered: Vec<(String, String)> = raw_pairs
        .iter()
        .filter(|(key, _)| !PASSWORD_QUERY_KEYS.contains(&key.to_ascii_lowercase().as_str()))
        .cloned()
        .collect();
    if filtered.len() != raw_pairs.len() {
        changed = true;
        if filtered.is_empty() {
            parsed.set_query(None);
        } else {
            let mut pairs = parsed.query_pairs_mut();
            pairs.clear();
            for (key, value) in &filtered {
                pairs.append_pair(key, value);
            }
        }
    }
    if changed {
        parsed.to_string()
    } else {
        trimmed.to_owned()
    }
}

/// Strips credentials, sensitive/volatile query parameters, and fragments for safe display in logs and History aliases.
pub fn sanitize_url_for_display(url: &str) -> String {
    let trimmed = url.trim();
    let Ok(mut parsed) = Url::parse(trimmed) else {
        return trimmed.split('#').next().unwrap_or("").to_owned();
    };
    let _ = parsed.set_username("");
    let _ = parsed.set_password(None);
    parsed.set_fragment(None);
    let raw_pairs: Vec<(String, String)> = parsed
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    let filtered: Vec<(String, String)> = raw_pairs
        .iter()
        .filter(|(key, _)| {
            let lower = key.to_ascii_lowercase();
            !VOLATILE_QUERY_KEYS.contains(&lower.as_str()) && !lower.starts_with("x-amz-")
        })
        .cloned()
        .collect();
    if filtered.is_empty() {
        parsed.set_query(None);
    } else if filtered.len() != raw_pairs.len() {
        let mut pairs = parsed.query_pairs_mut();
        pairs.clear();
        for (key, value) in &filtered {
            pairs.append_pair(key, value);
        }
    }
    parsed.to_string()
}

/// Lowercase host stripped of leading `www.`.
pub fn normalized_host(url: &str) -> Option<String> {
    let host = sites::host(url)?;
    let lower = host.to_ascii_lowercase();
    Some(lower.strip_prefix("www.").unwrap_or(&lower).to_owned())
}

/// Human-friendly host label for a mirror URL.
pub fn display_host_name(url: &str, fallback: Option<&str>) -> String {
    if let Some(host) = Host::of(url) {
        return host.name().to_owned();
    }
    if let Some(host) = sites::host(url) {
        if sites::on_domain(&host, "gofile.io") {
            return "Gofile".to_owned();
        }
        if sites::on_domain(&host, "pixeldrain.com") {
            return "Pixeldrain".to_owned();
        }
        if let Some(site) = MirrorSite::of(url) {
            return site.name().to_owned();
        }
    }
    fallback
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .or_else(|| normalized_host(url))
        .unwrap_or_else(|| "Mirror".to_owned())
}

/// The hosts a mirror can be read from, in the order they're taken without a preference.
pub fn mirror_hosts() -> Vec<MirrorHost> {
    // Sites of posts, not of files several hosts hold.
    let others = Host::all()
        .filter(|host| !matches!(host, Host::Fanbox | Host::Patreon) && !PREFERRED.contains(host));
    PREFERRED
        .into_iter()
        .chain(others)
        .map(|host| host.domains()[0])
        .chain(TOOL_HOSTS)
        .map(|domain| MirrorHost {
            domain: domain.to_owned(),
            name: display_host_name(&format!("https://{domain}/"), None),
        })
        .collect()
}

/// Preferred hosts as they're saved: only those of `mirror_hosts`, none twice.
pub fn normalized_preferred_hosts(domains: Vec<String>) -> Vec<String> {
    let known = mirror_hosts();
    let mut kept: Vec<String> = Vec::new();
    for domain in domains {
        if !kept.contains(&domain) && known.iter().any(|host| host.domain == domain) {
            kept.push(domain);
        }
    }
    kept
}

/// Has mirrors ranked by the user's hosts first from now on: at startup, and when the setting changes. Items already
/// read keep the mirror they're on.
pub fn prefer_hosts(domains: &[String]) {
    *PREFERRED_BY_USER
        .write()
        .unwrap_or_else(PoisonError::into_inner) = domains.to_vec();
}

/// Priority tuple for ordering mirrors: the user's preferred hosts, built-in `PREFERRED`, other built-in hosts,
/// `TOOL_HOSTS`, then everything else.
pub fn host_rank(url: &str) -> (u8, usize) {
    let preferred = PREFERRED_BY_USER
        .read()
        .unwrap_or_else(PoisonError::into_inner);
    host_rank_with(&preferred, url)
}

fn host_rank_with(preferred: &[String], url: &str) -> (u8, usize) {
    let host = Host::of(url);
    let site_host = sites::host(url);
    let on = |domain: &str| {
        site_host
            .as_deref()
            .is_some_and(|site_host| sites::on_domain(site_host, domain))
    };
    // By the host rather than its main domain alone: a host's links may be on another of its domains.
    let is_on = |domain: &String| match host {
        Some(host) => host.domains()[0] == domain,
        None => on(domain),
    };
    if let Some(index) = preferred.iter().position(is_on) {
        return (0, index);
    }
    if let Some(host) = host {
        return match PREFERRED.iter().position(|candidate| *candidate == host) {
            Some(index) => (1, index),
            None => (2, 0),
        };
    }
    match TOOL_HOSTS.iter().position(|domain| on(domain)) {
        Some(index) => (3, index),
        None => (4, 0),
    }
}

/// Whether `url` is a file's page on several hosts (MultiUp, Mirrored.to), which `resolve_all` reads.
pub(crate) fn is_mirror_page(url: &str) -> bool {
    MirrorSite::of(url).is_some()
}

/// Whether Tsundoku can read/download a mirror directly (built-in file host or `TOOL_HOSTS`).
pub fn is_supported_mirror(url: &str) -> bool {
    Host::of(url).is_some()
        || sites::host(url).is_some_and(|host| {
            TOOL_HOSTS
                .iter()
                .any(|domain| sites::on_domain(&host, domain))
        })
}

/// Sorts mirrors with alive before dead, downloadable `Mirror` entries before `Aggregator`/`ShortLink`, then by
/// `host_rank`.
pub fn rank_mirrors(mirrors: &mut [MirrorEntry]) {
    mirrors.sort_by_key(|entry| {
        let dead_group = u8::from(entry.status == MirrorStatus::Dead);
        let kind_group = match entry.kind {
            MirrorKind::Mirror => 0_u8,
            MirrorKind::Aggregator => 1_u8,
            MirrorKind::ShortLink => 2_u8,
        };
        (dead_group, kind_group, host_rank(&entry.url))
    });
}

fn status_priority(status: MirrorStatus) -> u8 {
    match status {
        MirrorStatus::Ready => 3,
        MirrorStatus::NeedsAccount | MirrorStatus::Failed | MirrorStatus::Dead => 2,
        MirrorStatus::Untried => 1,
    }
}

/// Inserts or updates a single mirror entry by `canonical_mirror_url`, returning whether anything changed.
pub fn ensure_mirror(mirrors: &mut Vec<MirrorEntry>, mut entry: MirrorEntry) -> bool {
    entry.url = sanitize_url_for_storage(&entry.url);
    entry.host_name = display_host_name(&entry.url, Some(&entry.host_name));
    let key = canonical_mirror_url(&entry.url);
    if let Some(current) = mirrors
        .iter_mut()
        .find(|item| canonical_mirror_url(&item.url) == key)
    {
        let mut changed = false;
        if status_priority(entry.status) > status_priority(current.status)
            || (entry.status != current.status
                && matches!(
                    entry.status,
                    MirrorStatus::Ready
                        | MirrorStatus::Dead
                        | MirrorStatus::NeedsAccount
                        | MirrorStatus::Failed
                )
                && current.status != MirrorStatus::Untried)
        {
            current.status = entry.status;
            current.error_kind = entry.error_kind;
            changed = true;
        } else if entry.error_kind.is_some() && current.error_kind.is_none() {
            current.error_kind = entry.error_kind;
            changed = true;
        }
        if current.site.is_none() && entry.site.is_some() {
            current.site = entry.site;
            changed = true;
        }
        if current.video_id.is_none() && entry.video_id.is_some() {
            current.video_id = entry.video_id;
            changed = true;
        }
        if current.checksum.is_none() && entry.checksum.is_some() {
            current.checksum = entry.checksum;
            changed = true;
        }
        if current.kind != MirrorKind::Mirror && entry.kind == MirrorKind::Mirror {
            current.kind = MirrorKind::Mirror;
            changed = true;
        }
        if changed {
            rank_mirrors(mirrors);
        }
        return changed;
    }
    mirrors.push(entry);
    rank_mirrors(mirrors);
    true
}

/// Merges `incoming` into `existing`, deduplicating by `canonical_mirror_url`, keeping richer metadata/status, and
/// re-ranking. Returns `true` if any new entry was added or an existing entry changed.
pub fn merge_mirrors(existing: &mut Vec<MirrorEntry>, incoming: &[MirrorEntry]) -> bool {
    let mut changed = false;
    for entry in incoming {
        if ensure_mirror(existing, entry.clone()) {
            changed = true;
        }
    }
    changed
}

/// Sets the status (and optional error kind) for a specific URL in `mirrors` if present, or adds it as a `Mirror`.
pub fn set_mirror_status(
    mirrors: &mut Vec<MirrorEntry>,
    url: &str,
    status: MirrorStatus,
    error_kind: Option<&str>,
) -> bool {
    let sanitized = sanitize_url_for_storage(url);
    let key = canonical_mirror_url(&sanitized);
    if let Some(current) = mirrors
        .iter_mut()
        .find(|item| canonical_mirror_url(&item.url) == key)
    {
        let next_error = error_kind.map(str::to_owned);
        let changed = current.status != status || current.error_kind != next_error;
        current.status = status;
        current.error_kind = next_error;
        if changed {
            rank_mirrors(mirrors);
        }
        return changed;
    }
    ensure_mirror(
        mirrors,
        MirrorEntry {
            host_name: display_host_name(&sanitized, None),
            url: sanitized,
            status,
            kind: MirrorKind::Mirror,
            error_kind: error_kind.map(str::to_owned),
            site: None,
            video_id: None,
            checksum: None,
        },
    )
}

/// Picks the next highest-ranked downloadable mirror other than `active_url`: prefers `Untried`, falls back to `Ready`.
pub fn next_untried_mirror<'a>(
    mirrors: &'a [MirrorEntry],
    active_url: &str,
) -> Option<&'a MirrorEntry> {
    let active_key = canonical_mirror_url(active_url);
    let candidates = || {
        mirrors.iter().filter(|entry| {
            entry.kind == MirrorKind::Mirror && canonical_mirror_url(&entry.url) != active_key
        })
    };
    candidates()
        .filter(|entry| entry.status == MirrorStatus::Untried)
        .min_by_key(|entry| host_rank(&entry.url))
        .or_else(|| {
            candidates()
                .filter(|entry| entry.status == MirrorStatus::Ready)
                .min_by_key(|entry| host_rank(&entry.url))
        })
}

/// Builds a `MirrorEntry` from a successfully read `VideoInfo`.
pub fn mirror_from_video(video: &VideoInfo, status: MirrorStatus) -> MirrorEntry {
    let url = sanitize_url_for_storage(&video.url);
    MirrorEntry {
        host_name: display_host_name(&url, Some(&video.site_name)),
        url,
        status,
        kind: MirrorKind::Mirror,
        error_kind: None,
        site: Some(video.site.clone()),
        video_id: Some(video.video_id.clone()),
        checksum: video.checksum.clone(),
    }
}

/// Maps a `PreviewError` to a mirror status and compact error kind tag.
pub fn status_from_preview_error(error: &PreviewError) -> (MirrorStatus, &'static str) {
    match error {
        PreviewError::Unavailable { .. } => (MirrorStatus::Dead, "unavailable"),
        PreviewError::NoVideo { .. } => (MirrorStatus::Dead, "noVideo"),
        PreviewError::LinkNotRecognized { .. } => (MirrorStatus::Dead, "linkNotRecognized"),
        PreviewError::UnsupportedSite => (MirrorStatus::Dead, "unsupportedSite"),
        PreviewError::LinkIncomplete { .. } => (MirrorStatus::Dead, "linkIncomplete"),
        PreviewError::SignInRequired { .. } => (MirrorStatus::NeedsAccount, "signInRequired"),
        PreviewError::PixivSignInNeeded { .. } => (MirrorStatus::NeedsAccount, "pixivSignInNeeded"),
        PreviewError::FanboxSignInNeeded { .. } => {
            (MirrorStatus::NeedsAccount, "fanboxSignInNeeded")
        }
        PreviewError::SubscribersOnly { .. } => (MirrorStatus::NeedsAccount, "subscribersOnly"),
        PreviewError::LimitReached { .. } => (MirrorStatus::Failed, "limitReached"),
        PreviewError::WaitBetweenDownloads { .. } => (MirrorStatus::Failed, "waitBetweenDownloads"),
        PreviewError::TooManyRequests { .. } => (MirrorStatus::Failed, "tooManyRequests"),
        PreviewError::BrowserCheck { .. } => (MirrorStatus::Failed, "browserCheck"),
        PreviewError::PasswordNeeded { .. } => (MirrorStatus::Failed, "passwordNeeded"),
        PreviewError::PasswordProtected { .. } => (MirrorStatus::Failed, "passwordProtected"),
        PreviewError::Network { .. } => (MirrorStatus::Failed, "network"),
        PreviewError::SiteError { .. } => (MirrorStatus::Failed, "siteError"),
        _ => (MirrorStatus::Failed, "failed"),
    }
}

/// Maps a `DownloadError` to a mirror status and compact error kind tag.
pub fn status_from_download_error(error: &DownloadError) -> (MirrorStatus, &'static str) {
    match error {
        DownloadError::YtDlp { error } => status_from_preview_error(error),
        DownloadError::DirectLinkExpired { .. } => (MirrorStatus::Dead, "directLinkExpired"),
        DownloadError::PickedFilesGone => (MirrorStatus::Dead, "pickedFilesGone"),
        DownloadError::Damaged { .. } => (MirrorStatus::Failed, "damaged"),
        DownloadError::WindowDownloadStopped { .. } => {
            (MirrorStatus::Failed, "windowDownloadStopped")
        }
        _ => (MirrorStatus::Failed, "failed"),
    }
}

/// Whether an initial read failure should automatically step to the next ranked alive mirror.
pub fn should_auto_fallback(error: &PreviewError) -> bool {
    matches!(
        error,
        PreviewError::Unavailable { .. }
            | PreviewError::NoVideo { .. }
            | PreviewError::LinkNotRecognized { .. }
            | PreviewError::UnsupportedSite
            | PreviewError::LinkIncomplete { .. }
            | PreviewError::SignInRequired { .. }
            | PreviewError::PixivSignInNeeded { .. }
            | PreviewError::FanboxSignInNeeded { .. }
            | PreviewError::SubscribersOnly { .. }
            | PreviewError::LimitReached { .. }
            | PreviewError::WaitBetweenDownloads { .. }
            | PreviewError::TooManyRequests { .. }
            | PreviewError::BrowserCheck { .. }
            | PreviewError::SiteError { .. }
            | PreviewError::Failed { .. }
            | PreviewError::Network { .. }
    )
}

/// Full mirror resolution for an aggregator page (`MultiUp`, `Mirrored.to`); `None` for any other link.
pub fn resolve_all(
    link: &str,
    cancel: &CancelToken,
) -> Option<Result<ResolvedMirrors, PreviewError>> {
    let site = MirrorSite::of(link)?;
    Some(resolve_all_on(site, link, cancel))
}

/// The top-ranked supported mirror link for a mirror page; `None` for any other link.
pub fn resolve(link: &str, cancel: &CancelToken) -> Option<Result<String, PreviewError>> {
    resolve_all(link, cancel).map(|result| {
        result.and_then(|resolved| {
            resolved
                .mirrors
                .iter()
                .find(|entry| entry.status != MirrorStatus::Dead && is_supported_mirror(&entry.url))
                .map(|entry| entry.url.clone())
                .ok_or_else(|| PreviewError::NoSupportedMirror {
                    site: resolved.site_name,
                    mirrors: resolved
                        .mirrors
                        .iter()
                        .map(|entry| entry.host_name.clone())
                        .collect(),
                })
        })
    })
}

fn resolve_all_on(
    site: MirrorSite,
    link: &str,
    cancel: &CancelToken,
) -> Result<ResolvedMirrors, PreviewError> {
    let client = hosts::tsundoku_client()?;
    let not_recognized = || PreviewError::LinkNotRecognized {
        site: site.name().to_owned(),
    };
    let raw = match site {
        MirrorSite::MultiUp => {
            multiup::mirrors(&client, link, cancel)?.ok_or_else(not_recognized)?
        }
        MirrorSite::MirroredTo => {
            mirrored::mirrors(&client, link, cancel)?.ok_or_else(not_recognized)?
        }
    };
    let has_supported_alive = raw
        .iter()
        .any(|mirror| !mirror.dead && is_supported_mirror(&mirror.link));
    if !has_supported_alive {
        return Err(PreviewError::NoSupportedMirror {
            site: site.name().to_owned(),
            mirrors: host_names(&raw),
        });
    }
    let mut mirrors = Vec::new();
    for mirror in raw {
        let sanitized = sanitize_url_for_storage(&mirror.link);
        ensure_mirror(
            &mut mirrors,
            MirrorEntry {
                host_name: display_host_name(&sanitized, Some(&mirror.host_name)),
                url: sanitized,
                status: if mirror.dead {
                    MirrorStatus::Dead
                } else {
                    MirrorStatus::Untried
                },
                kind: MirrorKind::Mirror,
                error_kind: mirror.dead.then(|| "dead".to_owned()),
                site: None,
                video_id: None,
                checksum: None,
            },
        );
    }
    rank_mirrors(&mut mirrors);
    Ok(ResolvedMirrors {
        site_name: site.name().to_owned(),
        aggregator_url: sanitize_url_for_storage(link),
        mirrors,
    })
}

/// The hosts a page's mirrors are on, each once.
fn host_names(mirrors: &[Mirror]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for mirror in mirrors {
        if !names.contains(&mirror.host_name) {
            names.push(mirror.host_name.clone());
        }
    }
    names
}

/// Normalized file identity used for Layer 2 cross-host matching across Pending, Downloads, and History.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileIdentity {
    Single {
        normalized_name: Option<String>,
        size: u64,
        checksum: Option<String>,
    },
    Folder {
        total_bytes: u64,
        files: Vec<(String, u64)>,
    },
}

/// Whether a filename is empty or a generic placeholder that must never match across hosts.
pub fn is_generic_filename(name: &str) -> bool {
    let safe = hosts::safe_name(name);
    let trimmed = safe.trim();
    if trimmed.is_empty() {
        return true;
    }
    let stem = Path::new(trimmed)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(trimmed)
        .trim()
        .to_ascii_lowercase();
    stem.len() < 2 || GENERIC_STEMS.contains(&stem.as_str())
}

/// Normalizes a single file name for case-insensitive comparison, rejecting generic placeholder names.
pub fn normalized_filename(name: &str) -> Option<String> {
    let safe = hosts::safe_name(name);
    let trimmed = safe.trim();
    if trimmed.is_empty() || is_generic_filename(trimmed) {
        return None;
    }
    Some(trimmed.to_ascii_lowercase())
}

/// Total known non-zero byte size of a `VideoInfo`, when available (excluding unknown-size direct downloads).
pub fn known_total_bytes(video: &VideoInfo) -> Option<u64> {
    if let Some(files) = video.files {
        if video
            .direct
            .as_ref()
            .is_some_and(|direct| direct.size_unknown)
        {
            return None;
        }
        return (files.bytes > 0).then_some(files.bytes);
    }
    if video.post.is_some()
        && !video.post_files.is_empty()
        && video
            .post_files
            .iter()
            .all(|file| file.size.is_some_and(|bytes| bytes > 0))
    {
        let total: u64 = video.post_files.iter().filter_map(|file| file.size).sum();
        return (total > 0).then_some(total);
    }
    None
}

/// Extracts normalized single-file or multi-file folder identity from `VideoInfo`, when it represents downloadable
/// file(s) (built-in file hosts, direct HTTP files, or gallery-dl file hosts like Gofile/Pixeldrain).
pub fn file_identity(video: &VideoInfo) -> Option<FileIdentity> {
    let checksum = video
        .checksum
        .as_deref()
        .map(|hash| hash.trim().to_ascii_lowercase())
        .filter(|hash| !hash.is_empty());

    // Multi-file built-in share (`shared_files`).
    if !video.shared_files.is_empty() {
        let total_bytes = known_total_bytes(video)
            .unwrap_or_else(|| video.shared_files.iter().map(|file| file.size).sum::<u64>());
        let root_prefix = format!("{}/", hosts::safe_name(&video.title).to_ascii_lowercase());
        let mut files: Vec<(String, u64)> = video
            .shared_files
            .iter()
            .map(|file| {
                let norm = file.path.replace('\\', "/").to_ascii_lowercase();
                let stripped = norm
                    .strip_prefix(&root_prefix)
                    .unwrap_or(&norm)
                    .trim_start_matches('/')
                    .to_owned();
                (stripped, file.size)
            })
            .collect();
        files.sort();
        if total_bytes > 0 && !files.is_empty() {
            return Some(FileIdentity::Folder { total_bytes, files });
        }
        return None;
    }

    // Built-in single-file share or direct HTTP file.
    if let Some(files) = video.files
        && files.count == 1
    {
        let size = known_total_bytes(video).unwrap_or(0);
        if size == 0 && checksum.is_none() {
            return None;
        }
        return Some(FileIdentity::Single {
            normalized_name: normalized_filename(&video.title),
            size,
            checksum,
        });
    }

    // Gallery-dl file host (`post_files` where every entry carries a filename and non-zero byte size, e.g., Gofile /
    // Pixeldrain).
    if video.post.is_some() && !video.post_files.is_empty() {
        let all_named_sized = video
            .post_files
            .iter()
            .all(|file| file.name.is_some() && file.size.is_some_and(|bytes| bytes > 0));
        if all_named_sized {
            if video.post_files.len() == 1 {
                let only = &video.post_files[0];
                let name = only.name.as_deref().unwrap_or(&video.title);
                let size = only.size.unwrap_or(0);
                return Some(FileIdentity::Single {
                    normalized_name: normalized_filename(name),
                    size,
                    checksum,
                });
            }
            let mut files: Vec<(String, u64)> = video
                .post_files
                .iter()
                .map(|file| {
                    let norm = hosts::safe_name(file.name.as_deref().unwrap_or_default())
                        .to_ascii_lowercase();
                    (norm, file.size.unwrap_or(0))
                })
                .collect();
            let total_bytes: u64 = files.iter().map(|(_, size)| *size).sum();
            files.sort();
            if total_bytes > 0 {
                return Some(FileIdentity::Folder { total_bytes, files });
            }
        }
    }

    // Fallback when only a checksum is present.
    checksum.map(|checksum| FileIdentity::Single {
        normalized_name: normalized_filename(&video.title),
        size: 0,
        checksum: Some(checksum),
    })
}

/// Returns `true` when two `VideoInfo`s represent the exact same file across hosts (or share a checksum).
/// Never folds two items whose known non-zero byte sizes disagree.
pub fn same_file_identity(first: &VideoInfo, second: &VideoInfo) -> bool {
    if first.site == second.site && first.video_id == second.video_id {
        return true;
    }
    let size_a = known_total_bytes(first);
    let size_b = known_total_bytes(second);
    if let (Some(a), Some(b)) = (size_a, size_b)
        && a != b
    {
        return false;
    }
    if let (Some(hash_a), Some(hash_b)) = (
        first
            .checksum
            .as_deref()
            .map(str::trim)
            .filter(|h| !h.is_empty()),
        second
            .checksum
            .as_deref()
            .map(str::trim)
            .filter(|h| !h.is_empty()),
    ) && hash_a.eq_ignore_ascii_case(hash_b)
    {
        return true;
    }
    let host_a = normalized_host(&first.url);
    let host_b = normalized_host(&second.url);
    if host_a == host_b || first.site == second.site {
        return false;
    }
    match (file_identity(first), file_identity(second)) {
        (
            Some(FileIdentity::Single {
                normalized_name: Some(name_a),
                size: bytes_a,
                ..
            }),
            Some(FileIdentity::Single {
                normalized_name: Some(name_b),
                size: bytes_b,
                ..
            }),
        ) => bytes_a > 0 && bytes_a == bytes_b && name_a == name_b,
        (
            Some(FileIdentity::Folder {
                total_bytes: total_a,
                files: files_a,
            }),
            Some(FileIdentity::Folder {
                total_bytes: total_b,
                files: files_b,
            }),
        ) => total_a > 0 && total_a == total_b && files_a == files_b,
        _ => false,
    }
}

/// Extracts a non-generic filename with extension from a URL's path slug (Layer 3 same-batch cue).
pub fn url_slug_filename(url: &str) -> Option<String> {
    let parsed = Url::parse(url.trim()).ok()?;
    let segments: Vec<&str> = parsed
        .path_segments()?
        .filter(|segment| !segment.is_empty())
        .collect();
    for segment in segments.into_iter().rev() {
        let lower = segment.to_ascii_lowercase();
        if lower == "file" || lower == "download" || lower == "view" {
            continue;
        }
        let decoded = hosts::percent_decode(segment);
        let stripped = decoded
            .strip_suffix("_links")
            .unwrap_or(&decoded)
            .trim()
            .to_owned();
        let candidate = strip_web_page_wrapper(&stripped);
        let Some(ext) = Path::new(&candidate)
            .extension()
            .and_then(|ext| ext.to_str())
        else {
            continue;
        };
        let ext_lower = ext.to_ascii_lowercase();
        if ext_lower.is_empty()
            || ext_lower.len() > 8
            || !ext_lower.chars().all(|ch| ch.is_ascii_alphanumeric())
            || WEB_PAGE_EXTENSIONS.contains(&ext_lower.as_str())
        {
            continue;
        }
        if let Some(norm) = normalized_filename(&candidate) {
            return Some(norm);
        }
    }
    None
}

fn strip_web_page_wrapper(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    for suffix in [".html", ".htm"] {
        if lower.ends_with(suffix) {
            let inner = &name[..name.len() - suffix.len()];
            if Path::new(inner).extension().is_some() {
                return inner.to_owned();
            }
        }
    }
    name.to_owned()
}

/// Whether two URLs arriving in the same batch share a non-generic filename-with-extension across distinct hosts.
pub fn shares_batch_slug(
    url_a: &str,
    title_a: Option<&str>,
    url_b: &str,
    title_b: Option<&str>,
) -> bool {
    let (Some(host_a), Some(host_b)) = (normalized_host(url_a), normalized_host(url_b)) else {
        return false;
    };
    if host_a == host_b {
        return false;
    }
    let name_a = title_a
        .and_then(filename_with_extension)
        .or_else(|| url_slug_filename(url_a));
    let name_b = title_b
        .and_then(filename_with_extension)
        .or_else(|| url_slug_filename(url_b));
    matches!((name_a, name_b), (Some(a), Some(b)) if a == b)
}

fn filename_with_extension(title: &str) -> Option<String> {
    let trimmed = title.trim();
    let ext = Path::new(trimmed)
        .extension()
        .and_then(|ext| ext.to_str())?;
    let ext_lower = ext.to_ascii_lowercase();
    if ext_lower.is_empty()
        || ext_lower.len() > 8
        || !ext_lower.chars().all(|ch| ch.is_ascii_alphanumeric())
        || WEB_PAGE_EXTENSIONS.contains(&ext_lower.as_str())
    {
        return None;
    }
    normalized_filename(trimmed)
}

/// An http or https link, as a mirror's.
fn web_link(link: &str) -> Option<Url> {
    Url::parse(link)
        .ok()
        .filter(|url| matches!(url.scheme(), "https" | "http") && url.host_str().is_some())
}

/// An attribute's value in a tag (` name="value"`).
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let marker = format!(" {name}=\"");
    let start = tag.find(&marker)? + marker.len();
    let length = tag[start..].find('"')?;
    Some(&tag[start..start + length])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::{FileContents, PostContents, PostFile, SharedFile};

    fn base_video(site: &str, id: &str, url: &str, title: &str) -> VideoInfo {
        VideoInfo {
            site: site.to_owned(),
            site_name: site.to_owned(),
            video_id: id.to_owned(),
            url: url.to_owned(),
            title: title.to_owned(),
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

    fn mirror(link: &str, host_name: &str, dead: bool) -> Mirror {
        Mirror {
            link: link.to_owned(),
            host_name: host_name.to_owned(),
            dead,
        }
    }

    fn choose(mirrors: &[Mirror]) -> Option<&Mirror> {
        let alive = || mirrors.iter().filter(|mirror| !mirror.dead);
        PREFERRED
            .iter()
            .find_map(|preferred| alive().find(|mirror| Host::of(&mirror.link) == Some(*preferred)))
            .or_else(|| {
                TOOL_HOSTS.iter().find_map(|domain| {
                    alive().find(|mirror| {
                        sites::host(&mirror.link)
                            .is_some_and(|host| sites::on_domain(&host, domain))
                    })
                })
            })
    }

    #[test]
    fn knows_mirror_pages() {
        assert_eq!(
            MirrorSite::of("https://multiup.io/download/080e3fb87debea6e9818d55aa1c68b43/test.txt"),
            Some(MirrorSite::MultiUp)
        );
        assert_eq!(
            MirrorSite::of("https://www.mirrored.to/files/A6B0D72A/Sample.7z_links"),
            Some(MirrorSite::MirroredTo)
        );
        assert_eq!(
            MirrorSite::of("https://mir.cr/A6B0D72A"),
            Some(MirrorSite::MirroredTo)
        );
        assert_eq!(MirrorSite::of("https://www.mediafire.com/file/abc"), None);
    }

    #[test]
    fn takes_its_own_hosts_first_then_the_tools() {
        let mirrors = [
            mirror(
                "https://clicknupload.click/8qa3vg6x38zq",
                "clicknupload.click",
                false,
            ),
            mirror("https://gofile.io/d/YunkYlsN", "GoFileIo", false),
            mirror("https://1fichier.com/?abcdefghij", "1fichier.com", false),
            mirror("https://mega.nz/file/AbCdEf12#key", "mega.nz", true),
            mirror(
                "https://www.mediafire.com/file/abc123",
                "mediafire.com",
                false,
            ),
        ];
        assert_eq!(
            choose(&mirrors).map(|mirror| mirror.link.as_str()),
            Some("https://www.mediafire.com/file/abc123"),
            "MEGA's is dead, and 1fichier comes last of Tsundoku's own"
        );
        assert_eq!(
            choose(&mirrors[..2]).map(|mirror| mirror.link.as_str()),
            Some("https://gofile.io/d/YunkYlsN"),
            "a site the tools read, when none is Tsundoku's own"
        );
        assert_eq!(choose(&mirrors[..1]), None);
        assert_eq!(
            host_names(&mirrors),
            [
                "clicknupload.click",
                "GoFileIo",
                "1fichier.com",
                "mega.nz",
                "mediafire.com"
            ]
        );
    }

    #[test]
    fn canonicalizes_and_sanitizes_mirror_urls() {
        assert_eq!(
            canonical_mirror_url(
                "https://www.MediaFire.com/file/abc123/pack.zip/?utm_source=x&token=secret#frag"
            ),
            "https://mediafire.com/file/abc123/pack.zip"
        );
        assert_eq!(
            canonical_mirror_url("https://1fichier.com/?abc123&pass=hunter2"),
            canonical_mirror_url("https://1fichier.com/?abc123")
        );
        assert_ne!(
            canonical_mirror_url("https://1fichier.com/?abc123"),
            canonical_mirror_url("https://1fichier.com/?xyz999")
        );
        assert_eq!(
            sanitize_url_for_storage("https://user:pass@mega.nz/file/ID?password=123#SecretKey"),
            "https://mega.nz/file/ID#SecretKey"
        );
        assert_eq!(
            sanitize_url_for_display("https://user:pass@mega.nz/file/ID?token=abc#SecretKey"),
            "https://mega.nz/file/ID"
        );
    }

    #[test]
    fn matches_cross_host_file_identities_safely() {
        let mut a = base_video(
            "mediafire",
            "mf1",
            "https://www.mediafire.com/file/mf1/ModPack_v2.7z/file",
            "ModPack_v2.7z",
        );
        a.files = Some(FileContents {
            count: 1,
            bytes: 4096,
        });
        let mut b = base_video(
            "mega",
            "mg1",
            "https://mega.nz/file/mg1#key",
            "modpack_v2.7z",
        );
        b.files = Some(FileContents {
            count: 1,
            bytes: 4096,
        });
        assert!(same_file_identity(&a, &b));

        // Mismatched known non-zero sizes must never fold even with same name/checksum.
        b.files = Some(FileContents {
            count: 1,
            bytes: 8192,
        });
        a.checksum = Some("sha256:abc".to_owned());
        b.checksum = Some("sha256:abc".to_owned());
        assert!(!same_file_identity(&a, &b));

        // Matching checksum with identical sizes matches even with different filenames.
        b.files = Some(FileContents {
            count: 1,
            bytes: 4096,
        });
        b.title = "renamed.7z".to_owned();
        assert!(same_file_identity(&a, &b));

        // Generic filename must not match without a checksum.
        a.checksum = None;
        b.checksum = None;
        a.title = "file.zip".to_owned();
        b.title = "file.zip".to_owned();
        assert!(!same_file_identity(&a, &b));

        // Same host with distinct IDs must not match by name+size alone.
        a.title = "ModPack_v2.7z".to_owned();
        let mut c = a.clone();
        c.video_id = "mf2".to_owned();
        c.url = "https://www.mediafire.com/file/mf2/ModPack_v2.7z/file".to_owned();
        assert!(!same_file_identity(&a, &c));
    }

    #[test]
    fn matches_multi_file_shared_folders_and_gallery_hosts() {
        let mut mega = base_video(
            "mega",
            "mgf",
            "https://mega.nz/folder/mgf#key",
            "Release_v1",
        );
        mega.files = Some(FileContents {
            count: 2,
            bytes: 300,
        });
        mega.shared_files = vec![
            SharedFile {
                path: "Release_v1/a.bin".to_owned(),
                size: 100,
                picked: true,
                thumbnail_url: None,
            },
            SharedFile {
                path: "Release_v1/sub/b.bin".to_owned(),
                size: 200,
                picked: true,
                thumbnail_url: None,
            },
        ];

        let mut gdrive = base_video(
            "googledrive",
            "gdf",
            "https://drive.google.com/drive/folders/gdf",
            "Release v1 Mirror",
        );
        gdrive.files = Some(FileContents {
            count: 2,
            bytes: 300,
        });
        gdrive.shared_files = vec![
            SharedFile {
                path: "Release v1 Mirror/sub/b.bin".to_owned(),
                size: 200,
                picked: true,
                thumbnail_url: None,
            },
            SharedFile {
                path: "Release v1 Mirror/a.bin".to_owned(),
                size: 100,
                picked: true,
                thumbnail_url: None,
            },
        ];
        assert!(same_file_identity(&mega, &gdrive));

        // Gallery-dl file host (e.g. Pixeldrain) single file matches built-in MediaFire.
        let mut mf = base_video(
            "mediafire",
            "mf9",
            "https://www.mediafire.com/file/mf9/YAOCTRU_v11.0.zip/file",
            "YAOCTRU_v11.0.zip",
        );
        mf.files = Some(FileContents {
            count: 1,
            bytes: 10_315,
        });
        let mut pd = base_video(
            "pixeldrain",
            "pd9",
            "https://pixeldrain.com/u/pd9",
            "YAOCTRU_v11.0.zip",
        );
        pd.post = Some(PostContents {
            images: 0,
            videos: 0,
            others: 1,
        });
        pd.post_files = vec![PostFile {
            number: 1,
            video: false,
            thumbnail_url: None,
            picked: true,
            name: Some("YAOCTRU_v11.0.zip".to_owned()),
            size: Some(10_315),
        }];
        assert!(same_file_identity(&mf, &pd));
    }

    #[test]
    fn extracts_and_matches_batch_slugs() {
        assert_eq!(
            url_slug_filename("https://www.mediafire.com/file/abc123/Cool_Pack_v3.7z/file"),
            Some("cool_pack_v3.7z".to_owned())
        );
        assert_eq!(
            url_slug_filename("https://www.upload.ee/files/12345/Cool_Pack_v3.7z.html"),
            Some("cool_pack_v3.7z".to_owned())
        );
        assert_eq!(
            url_slug_filename("https://example.com/download/file.zip"),
            None
        );
        assert!(shares_batch_slug(
            "https://www.mediafire.com/file/abc123/Cool_Pack_v3.7z/file",
            None,
            "https://www.upload.ee/files/12345/Cool_Pack_v3.7z.html",
            None,
        ));
        assert!(!shares_batch_slug(
            "https://www.mediafire.com/file/abc123/Cool_Pack_v3.7z/file",
            None,
            "https://www.mediafire.com/file/def456/Cool_Pack_v3.7z/file",
            None,
        ));
    }

    #[test]
    fn preferred_hosts_come_before_the_usual_order() {
        let preferred = ["gofile.io".to_owned(), "mediafire.com".to_owned()];
        let rank = |url| host_rank_with(&preferred, url);
        let gofile = rank("https://gofile.io/d/abc");
        let mediafire = rank("https://www.mediafire.com/file/abc");
        let drive = rank("https://drive.google.com/file/d/123/view");
        let mega = rank("https://mega.nz/file/abc#key");
        let pixeldrain = rank("https://pixeldrain.com/u/abc");
        let unknown = rank("https://example.com/file.zip");
        assert!(gofile < mediafire && mediafire < drive && drive < mega);
        assert!(mega < pixeldrain && pixeldrain < unknown);
        assert!(
            host_rank_with(&[], "https://drive.google.com/file/d/123/view")
                < host_rank_with(&[], "https://www.mediafire.com/file/abc")
        );
    }

    #[test]
    fn a_preferred_host_counts_on_all_its_domains() {
        for host in Host::all() {
            let preferred = [host.domains()[0].to_owned()];
            for domain in host.domains() {
                let url = format!("https://{domain}/file");
                // A domain two hosts share belongs to the first.
                if Host::of(&url) == Some(host) {
                    assert_eq!(host_rank_with(&preferred, &url), (0, 0), "{url}");
                }
            }
        }
    }

    #[test]
    fn preferred_hosts_are_kept_once_and_only_when_known() {
        let hosts = mirror_hosts();
        assert_eq!(hosts[0].name, "Google Drive");
        assert!(hosts.iter().any(|host| host.name == "Gofile"));
        assert!(!hosts.iter().any(|host| host.name == "Patreon"));
        let mut domains: Vec<_> = hosts.iter().map(|host| host.domain.clone()).collect();
        assert_eq!(normalized_preferred_hosts(domains.clone()), domains);
        domains.sort();
        domains.dedup();
        assert_eq!(domains.len(), hosts.len());
        let saved = ["mega.nz", "nowhere.example", "mediafire.com", "mega.nz"];
        assert_eq!(
            normalized_preferred_hosts(saved.map(str::to_owned).to_vec()),
            ["mega.nz", "mediafire.com"]
        );
    }

    #[test]
    fn ranks_and_picks_next_untried_mirror() {
        let mut list = Vec::new();
        ensure_mirror(
            &mut list,
            MirrorEntry {
                url: "https://1fichier.com/?id1".to_owned(),
                host_name: "1fichier.com".to_owned(),
                status: MirrorStatus::Untried,
                kind: MirrorKind::Mirror,
                error_kind: None,
                site: None,
                video_id: None,
                checksum: None,
            },
        );
        ensure_mirror(
            &mut list,
            MirrorEntry {
                url: "https://drive.google.com/file/d/123/view".to_owned(),
                host_name: "Google Drive".to_owned(),
                status: MirrorStatus::Dead,
                kind: MirrorKind::Mirror,
                error_kind: Some("dead".to_owned()),
                site: None,
                video_id: None,
                checksum: None,
            },
        );
        ensure_mirror(
            &mut list,
            MirrorEntry {
                url: "https://www.mediafire.com/file/abc".to_owned(),
                host_name: "MediaFire".to_owned(),
                status: MirrorStatus::Failed,
                kind: MirrorKind::Mirror,
                error_kind: Some("network".to_owned()),
                site: None,
                video_id: None,
                checksum: None,
            },
        );
        assert_eq!(list[0].host_name, "MediaFire");
        assert_eq!(list[1].host_name, "1fichier");
        assert_eq!(list[2].host_name, "Google Drive");
        assert_eq!(
            next_untried_mirror(&list, "https://www.mediafire.com/file/abc")
                .map(|m| m.host_name.as_str()),
            Some("1fichier")
        );
    }
}

/// A live check, run by hand when a mirror site changes: `MIRROR_LINKS="<link> <link>" cargo test -p tsundoku-core --lib
/// mirrors_live -- --ignored --nocapture`. It needs the network.
#[cfg(test)]
mod mirrors_live {
    use super::*;

    #[test]
    #[ignore = "needs the network"]
    fn mirrors_live_resolves_each_link() {
        let links = std::env::var("MIRROR_LINKS").unwrap_or_default();
        for link in links.split_whitespace() {
            println!(
                "{link}
  {:?}",
                resolve_all(link, &CancelToken::new())
            );
        }
    }
}
