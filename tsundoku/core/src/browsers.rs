//! The browsers on this PC, their profiles, and which sites each profile is signed in to, so yt-dlp and gallery-dl
//! read cookies from the right place without the user typing a profile path.
//!
//! Only cookie hosts, names and last-use times are read, never values. A browser keeps recent changes in its cookie
//! database's write-ahead log, so the database is read from a copy made with its `-wal` and `-shm` files. Chromium
//! browsers lock the database while they run, so their profiles count as unreadable until they're closed; Firefox
//! and its forks can be read while running. (The approach comes from Fuzen's RJ Library.)

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use reqwest::Url;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::debug_log::{self, Area};
use crate::extension_sign_ins;
use crate::metadata::{PreviewError, SignInCookies};
use crate::process::ProgramCommand;
use crate::settings::CookiesBrowser;
use crate::site_accounts::{self, SiteSignIn};
use crate::sites::{self, PacedSite, SignInSite};

/// Stable WebExtension `cookieStoreId` for Firefox/Zen's default (non-container) browsing context.
pub const DEFAULT_CONTAINER_STORE_ID: &str = "firefox-default";

static COOKIE_JAR_COUNT: AtomicU64 = AtomicU64::new(0);

/// Chromium counts time in microseconds from 1601, Unix from 1970.
const CHROMIUM_EPOCH_OFFSET_SECONDS: i64 = 11_644_473_600;

/// A Firefox-family container identity discovered from a browser profile's `containers.json` or `moz_cookies`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserContainer {
    /// Stable WebExtension `cookieStoreId`: `"firefox-default"` or `"firefox-container-<id>"`.
    pub store_id: String,
    /// Display name: `"No Container"`, `"Personal"`, `"Work"`, `"R-18"`, …
    pub name: String,
    /// Optional Firefox/Zen color token (`"blue"`, `"orange"`, `"pink"`, …).
    pub color: Option<String>,
    /// Tool `--cookies-from-browser` container token (`"none"` or `containers.json` name/l10n match),
    /// or `None` when the identity is nameless (e.g. Zen built-in IDs 1–4), contains `:`, or collides
    /// case-insensitively with another container name in the same profile.
    #[serde(skip)]
    pub(crate) tool_arg: Option<String>,
}

/// Unified browser, profile, and Firefox-family container selection (`None` everywhere means Automatic).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct CookieSource {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub browser: Option<CookiesBrowser>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub profile: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub container: Option<String>,
}

impl CookieSource {
    /// Returns a trimmed, normalized copy, or `None` when it represents Automatic.
    pub fn normalized(mut self) -> Option<Self> {
        if self.browser == Some(CookiesBrowser::Automatic) {
            self.browser = None;
        }
        self.profile = self.profile.and_then(|value| {
            let trimmed = value.trim().to_owned();
            (!trimmed.is_empty()).then_some(trimmed)
        });
        self.container = normalize_container_id(self.container.as_deref());
        if self
            .browser
            .is_some_and(|browser| !browser.is_firefox_family())
        {
            self.container = None;
        }
        (self.browser.is_some() || self.profile.is_some() || self.container.is_some())
            .then_some(self)
    }

    /// Builds a normalized `CookieSource` from optional parts (`None` if all parts normalize away).
    pub fn from_parts(
        browser: Option<CookiesBrowser>,
        profile: Option<&str>,
        container: Option<&str>,
    ) -> Option<Self> {
        Self {
            browser,
            profile: profile.map(str::to_owned),
            container: container.map(str::to_owned),
        }
        .normalized()
    }

    /// Builds a container-only `CookieSource` (used for legacy `cookie_container` / `siteContainers` migration).
    pub fn from_container(container: Option<&str>) -> Option<Self> {
        Self::from_parts(None, None, container)
    }

    /// Extracts `(cookie_browser, cookie_profile, cookie_container)` columns for SQLite persistence.
    pub fn to_sql_parts(
        source: Option<&Self>,
    ) -> (Option<&'static str>, Option<&str>, Option<&str>) {
        let Some(source) = source else {
            return (None, None, None);
        };
        let browser = source
            .browser
            .filter(|browser| *browser != CookiesBrowser::Automatic)
            .map(CookiesBrowser::as_storage_str);
        let profile = source
            .profile
            .as_deref()
            .map(str::trim)
            .filter(|profile| !profile.is_empty());
        let container = if source
            .browser
            .is_some_and(|browser| !browser.is_firefox_family())
        {
            None
        } else {
            source.container.as_deref()
        };
        (browser, profile, container)
    }

    /// Reconstructs a normalized `CookieSource` from SQLite `(cookie_browser, cookie_profile, cookie_container)`.
    pub fn from_sql_parts(
        browser: Option<String>,
        profile: Option<String>,
        container: Option<String>,
    ) -> Option<Self> {
        Self {
            browser: browser
                .as_deref()
                .and_then(CookiesBrowser::from_storage_str),
            profile,
            container,
        }
        .normalized()
    }
}

/// A discovered `(Browser, Profile, optional Container)` cookie source selectable in the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DiscoveredCookieSource {
    pub source: CookieSource,
    pub profile_name: String,
    pub container_name: Option<String>,
    pub container_color: Option<String>,
    pub is_default_profile: bool,
}

/// Concrete `Browser · Profile · Container` identity resolved and used for a fetch or Feed check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CookieAttribution {
    pub source: CookieSource,
    pub profile_name: String,
    pub container_name: Option<String>,
    pub container_color: Option<String>,
}

/// Both the CLI authentication argument and UI attribution resolved together for one link/request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedCookies {
    pub auth: CookieAuth,
    pub attribution: Option<CookieAttribution>,
}

/// Inputs evaluated in strict precedence: `explicit_source > rule_source > site_sources > global_choice`.
#[derive(Debug, Clone, Copy)]
pub struct CookieLookup<'a> {
    pub global_choice: Option<CookiesBrowser>,
    pub site_sources: &'a HashMap<String, CookieSource>,
    pub rule_source: Option<&'a CookieSource>,
    pub explicit_source: Option<&'a CookieSource>,
}

/// An ephemeral Netscape cookie-jar file exported for one container invocation and deleted on drop.
#[derive(Debug)]
pub struct TempCookieFile {
    pub path: PathBuf,
}

impl PartialEq for TempCookieFile {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
    }
}

impl Eq for TempCookieFile {}

impl Drop for TempCookieFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// How external download/preview tools (`yt-dlp` and `gallery-dl`) receive browser cookies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CookieAuth {
    /// Pass `--cookies-from-browser <spec>` (including optional `::<container>` suffix).
    FromBrowser(String),
    /// Pass `--cookies <temp_jar_path>` using an ephemeral Netscape cookie file (deleted on drop).
    NetscapeFile(Arc<TempCookieFile>),
}

impl CookieAuth {
    /// Wraps a `--cookies-from-browser` specification.
    pub fn from_browser(spec: impl Into<String>) -> Self {
        Self::FromBrowser(spec.into())
    }

    /// CLI flag/value pairs for string argument builders (`arguments` in runners).
    pub fn args(&self) -> [String; 2] {
        match self {
            Self::FromBrowser(spec) => ["--cookies-from-browser".to_owned(), spec.clone()],
            Self::NetscapeFile(jar) => [
                "--cookies".to_owned(),
                jar.path.to_string_lossy().into_owned(),
            ],
        }
    }

    /// CLI flag/value pairs preserving native OS path encoding for `ProgramCommand`.
    pub fn apply(&self, command: ProgramCommand) -> ProgramCommand {
        match self {
            Self::FromBrowser(spec) => command.arg("--cookies-from-browser").arg(spec),
            Self::NetscapeFile(jar) => command.arg("--cookies").arg(OsString::from(&jar.path)),
        }
    }
}

impl From<String> for CookieAuth {
    fn from(spec: String) -> Self {
        Self::FromBrowser(spec)
    }
}

impl From<&str> for CookieAuth {
    fn from(spec: &str) -> Self {
        Self::FromBrowser(spec.to_owned())
    }
}

/// Normalizes a WebExtension container ID (`"firefox-default"` or `"firefox-container-<positive digits>"`).
pub fn normalize_container_id(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed == DEFAULT_CONTAINER_STORE_ID {
        return Some(DEFAULT_CONTAINER_STORE_ID.to_owned());
    }
    let id = trimmed
        .strip_prefix("firefox-container-")
        .and_then(|num| num.parse::<u32>().ok())
        .filter(|num| *num > 0)?;
    Some(format!("firefox-container-{id}"))
}

fn container_store_id(context_id: Option<u32>) -> String {
    match context_id {
        Some(id) if id > 0 => format!("firefox-container-{id}"),
        _ => DEFAULT_CONTAINER_STORE_ID.to_owned(),
    }
}

/// Normalizes `site -> CookieSource` settings (keeping valid domains/keys and non-empty normalized sources).
pub fn normalize_site_cookie_sources(
    entries: HashMap<String, CookieSource>,
) -> HashMap<String, CookieSource> {
    entries
        .into_iter()
        .filter_map(|(site, source)| {
            let key = normalize_site_key(&site)?;
            let normalized = source.normalized()?;
            Some((key, normalized))
        })
        .collect()
}

/// Normalizes a site domain or URL key (`"https://www.X.com/i"` -> `"x.com"`).
pub(crate) fn normalize_site_key(raw: &str) -> Option<String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    let without_scheme = trimmed
        .split_once("://")
        .map_or(trimmed.as_str(), |(_, rest)| rest);
    let authority = without_scheme.split(['/', '?', '#']).next()?;
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = host.split(':').next()?;
    let host = host.strip_prefix("www.").unwrap_or(host).trim_matches('.');
    (!host.is_empty()).then(|| host.to_owned())
}

/// Resolves the per-site configured `CookieSource` for `link` (`x.com` matches `twitter.com`, subdomains match
/// parent domains, and arbitrary sites match by longest configured domain).
pub fn site_cookie_source_for(
    site_sources: &HashMap<String, CookieSource>,
    link: &str,
) -> Option<CookieSource> {
    if site_sources.is_empty() {
        return None;
    }
    if let Some(host) = sites::host(link) {
        let mut best: Option<(&str, &CookieSource)> = None;
        for (key, value) in site_sources {
            if sites::on_domain(&host, key)
                && best.is_none_or(|(best_key, _)| key.len() > best_key.len())
            {
                best = Some((key.as_str(), value));
            }
        }
        if let Some((_, source)) = best
            && let Some(normalized) = source.clone().normalized()
        {
            return Some(normalized);
        }
    }
    if let Some(known) = sites::sign_in_site(link) {
        if let Some(normalized) = site_sources
            .get(known.extractor)
            .and_then(|source| source.clone().normalized())
        {
            return Some(normalized);
        }
        for domain in known.domains {
            if let Some(normalized) = site_sources
                .get(*domain)
                .and_then(|source| source.clone().normalized())
            {
                return Some(normalized);
            }
        }
    }
    None
}

/// A browser profile found on this PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BrowserProfile {
    pub browser: CookiesBrowser,
    /// The profile's name in the browser, such as "Default" or "Work".
    pub name: String,
    /// The profile folder, which holds the cookie database.
    #[ts(type = "string")]
    pub path: PathBuf,
    /// The profile the browser opens by default.
    pub default: bool,
}

impl BrowserProfile {
    /// Stable profile identifier derived from its folder name (`Default`, `Profile 1`, `abc.Default (release)`).
    pub fn id(&self) -> String {
        self.path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map_or_else(|| self.name.clone(), str::to_owned)
    }

    /// The value for yt-dlp's and gallery-dl's `--cookies-from-browser`: the browser family's name and the profile
    /// folder. Both tools read Firefox's forks as Firefox, given the folder.
    pub fn cookies_arg(&self) -> String {
        format!("{}:{}", self.browser.yt_dlp_name(), self.path.display())
    }

    fn cookie_database(&self) -> Option<PathBuf> {
        let candidates: &[&[&str]] = if self.browser.is_firefox_family() {
            &[&["cookies.sqlite"]]
        } else {
            &[&["Network", "Cookies"], &["Cookies"]]
        };
        candidates
            .iter()
            .map(|parts| {
                parts
                    .iter()
                    .fold(self.path.clone(), |path, part| path.join(part))
            })
            .find(|path| path.is_file())
    }
}

/// The folders browsers keep their profiles in: `%APPDATA%` (roaming) and `%LOCALAPPDATA%` (local).
#[derive(Debug, Clone)]
pub struct BrowserRoots {
    pub roaming: PathBuf,
    pub local: PathBuf,
}

impl BrowserRoots {
    /// This user's folders, or `None` where Windows doesn't say.
    pub fn of_this_user() -> Option<Self> {
        Some(Self {
            roaming: dirs::config_dir()?,
            local: dirs::data_local_dir()?,
        })
    }
}

/// Where each Firefox-family browser keeps `profiles.ini`, under `%APPDATA%`.
const FIREFOX_FOLDERS: [(CookiesBrowser, &str); 5] = [
    (CookiesBrowser::Firefox, "Mozilla/Firefox"),
    (CookiesBrowser::Zen, "zen"),
    (CookiesBrowser::LibreWolf, "librewolf"),
    (CookiesBrowser::Floorp, "Floorp"),
    (CookiesBrowser::Waterfox, "Waterfox"),
];

/// Where each Chromium browser keeps its `User Data` folder, under `%LOCALAPPDATA%`. Dia is a packaged app, which has a
/// private one.
const CHROMIUM_FOLDERS: [(CookiesBrowser, &str); 6] = [
    (CookiesBrowser::Chrome, "Google/Chrome/User Data"),
    (CookiesBrowser::Edge, "Microsoft/Edge/User Data"),
    (
        CookiesBrowser::Brave,
        "BraveSoftware/Brave-Browser/User Data",
    ),
    (CookiesBrowser::Vivaldi, "Vivaldi/User Data"),
    (CookiesBrowser::Chromium, "Chromium/User Data"),
    (
        CookiesBrowser::Dia,
        "Packages/TheBrowserCompany.Dia_ttt1ap7aakyb4/LocalCache/Local/Dia/User Data",
    ),
];

/// The browsers used on this PC, by the folders they keep their profiles in, in the order Settings lists them.
pub fn used_browsers(roots: &BrowserRoots) -> Vec<CookiesBrowser> {
    const ORDER: [CookiesBrowser; 12] = [
        CookiesBrowser::Zen,
        CookiesBrowser::Dia,
        CookiesBrowser::Firefox,
        CookiesBrowser::LibreWolf,
        CookiesBrowser::Floorp,
        CookiesBrowser::Waterfox,
        CookiesBrowser::Chrome,
        CookiesBrowser::Edge,
        CookiesBrowser::Brave,
        CookiesBrowser::Vivaldi,
        CookiesBrowser::Opera,
        CookiesBrowser::Chromium,
    ];
    fn folder_of(
        folders: &'static [(CookiesBrowser, &'static str)],
        browser: CookiesBrowser,
    ) -> Option<&'static str> {
        folders
            .iter()
            .find(|(listed, _)| *listed == browser)
            .map(|(_, folder)| *folder)
    }
    ORDER
        .into_iter()
        .filter(|browser| {
            if let Some(folder) = folder_of(&FIREFOX_FOLDERS, *browser) {
                join_parts(&roots.roaming, folder)
                    .join("profiles.ini")
                    .is_file()
            } else if let Some(folder) = folder_of(&CHROMIUM_FOLDERS, *browser) {
                join_parts(&roots.local, folder).is_dir()
            } else {
                join_parts(&roots.roaming, "Opera Software/Opera Stable").is_dir()
            }
        })
        .collect()
}

/// What opens a browser when it hasn't said itself (`browser::Bridge::opener_of`): its program, which Windows finds by
/// name, or a packaged one's app.
pub fn usual_opener(browser: CookiesBrowser) -> Option<&'static str> {
    Some(match browser {
        CookiesBrowser::Dia => r"shell:AppsFolder\TheBrowserCompany.Dia_ttt1ap7aakyb4!Dia",
        CookiesBrowser::Edge => "msedge.exe",
        CookiesBrowser::Chrome => "chrome.exe",
        CookiesBrowser::Brave => "brave.exe",
        CookiesBrowser::Vivaldi => "vivaldi.exe",
        CookiesBrowser::Opera => "opera.exe",
        CookiesBrowser::Zen => "zen.exe",
        CookiesBrowser::Firefox => "firefox.exe",
        CookiesBrowser::LibreWolf => "librewolf.exe",
        CookiesBrowser::Floorp => "floorp.exe",
        CookiesBrowser::Waterfox => "waterfox.exe",
        CookiesBrowser::Automatic | CookiesBrowser::Chromium | CookiesBrowser::Tsundoku => {
            return None;
        }
    })
}

/// The page of a browser where an extension is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExtensionsPage {
    pub address: &'static str,
    /// Whether the browser goes there when it's started with the address. The others show a new tab instead, so the
    /// person pastes it.
    pub opens: bool,
}

/// Where extensions are installed in `browser`. Tried on 2026-12-31 with the browser closed and already open: Zen,
/// Firefox and Vivaldi go there, while Edge and Chrome show a new tab. Dia, Brave and Opera weren't tried, and are taken
/// for the most common.
pub fn extensions_page(browser: CookiesBrowser) -> ExtensionsPage {
    let (address, opens) = match browser {
        CookiesBrowser::Dia => ("dia://extensions", false),
        CookiesBrowser::Edge => ("edge://extensions", false),
        CookiesBrowser::Brave => ("brave://extensions", false),
        CookiesBrowser::Opera => ("opera://extensions", false),
        CookiesBrowser::Vivaldi => ("vivaldi://extensions", true),
        browser if browser.is_firefox_family() => ("about:addons", true),
        _ => ("chrome://extensions", false),
    };
    ExtensionsPage { address, opens }
}

/// Every browser profile with a cookie database, Firefox's family first.
pub fn find_profiles(roots: &BrowserRoots) -> Vec<BrowserProfile> {
    let mut profiles = Vec::new();
    for (browser, folder) in FIREFOX_FOLDERS {
        profiles.extend(firefox_profiles(
            browser,
            &join_parts(&roots.roaming, folder),
        ));
    }
    for (browser, folder) in CHROMIUM_FOLDERS {
        profiles.extend(chromium_profiles(
            browser,
            &join_parts(&roots.local, folder),
        ));
    }
    profiles.extend(opera_profile(&join_parts(
        &roots.roaming,
        "Opera Software/Opera Stable",
    )));
    profiles.retain(|profile| profile.cookie_database().is_some());
    profiles
}

/// A Firefox-family browser's profiles, from `profiles.ini`. The default is the one an install uses
/// (`[Install…] Default=`, in `installs.ini` or `profiles.ini`), else the one marked `Default=1`.
fn firefox_profiles(browser: CookiesBrowser, folder: &Path) -> Vec<BrowserProfile> {
    let Ok(profiles_ini) = fs::read_to_string(folder.join("profiles.ini")) else {
        return Vec::new();
    };
    let installs_ini = fs::read_to_string(folder.join("installs.ini")).unwrap_or_default();
    let sections = parse_ini(&profiles_ini);
    // installs.ini names its sections by install alone; profiles.ini repeats them as "Install<id>".
    let install_defaults: Vec<String> = parse_ini(&installs_ini)
        .into_iter()
        .chain(
            sections
                .iter()
                .filter(|(name, _)| {
                    name.get(..7)
                        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("Install"))
                })
                .cloned(),
        )
        .filter_map(|(_, keys)| value(&keys, "Default").map(normalize_ini_path))
        .collect();

    let mut profiles: Vec<(BrowserProfile, bool)> = sections
        .iter()
        .filter(|(name, _)| {
            name.get(..7)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("Profile"))
        })
        .filter_map(|(_, keys)| {
            let path = value(keys, "Path")?;
            let relative = value(keys, "IsRelative").is_none_or(|flag| flag == "1");
            let full_path = if relative {
                join_parts(folder, path)
            } else {
                PathBuf::from(path)
            };
            let profile = BrowserProfile {
                browser,
                name: value(keys, "Name").unwrap_or(path).to_owned(),
                path: full_path,
                default: install_defaults.contains(&normalize_ini_path(path)),
            };
            Some((profile, value(keys, "Default") == Some("1")))
        })
        .collect();
    if !profiles.iter().any(|(profile, _)| profile.default) {
        for (profile, marked) in &mut profiles {
            profile.default = *marked;
        }
    }
    profiles.into_iter().map(|(profile, _)| profile).collect()
}

/// A Chromium browser's profiles, from `Local State` (`info_cache`), falling back to scanning `Default` /
/// `Profile *` subdirectories if `Local State` is missing or omits `info_cache`.
fn chromium_profiles(browser: CookiesBrowser, user_data: &Path) -> Vec<BrowserProfile> {
    if let Ok(text) = fs::read_to_string(user_data.join("Local State"))
        && let Ok(state) = serde_json::from_str::<serde_json::Value>(&text)
    {
        let profile = &state["profile"];
        let last_used = profile["last_used"].as_str().unwrap_or("Default");
        if let Some(info_cache) = profile["info_cache"].as_object() {
            return info_cache
                .iter()
                .map(|(folder, info)| BrowserProfile {
                    browser,
                    name: info["name"].as_str().unwrap_or(folder).to_owned(),
                    path: user_data.join(folder),
                    default: folder == last_used,
                })
                .collect();
        }
    }
    let Ok(entries) = fs::read_dir(user_data) else {
        return Vec::new();
    };
    let mut dirs: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if !path.is_dir() {
                return None;
            }
            let name = entry.file_name().to_str()?.to_owned();
            if name != "Default" && !name.starts_with("Profile ") {
                return None;
            }
            (path.join("Network/Cookies").is_file() || path.join("Cookies").is_file())
                .then_some((name, path))
        })
        .collect();
    dirs.sort_by(|(a, _), (b, _)| a.cmp(b));
    dirs.into_iter()
        .map(|(name, path)| {
            let default = name == "Default";
            BrowserProfile {
                browser,
                name,
                path,
                default,
            }
        })
        .collect()
}

/// Opera keeps one profile, in its own folder or (newer versions) a `Default` folder inside it.
fn opera_profile(folder: &Path) -> Option<BrowserProfile> {
    let path = [folder.join("Default"), folder.to_path_buf()]
        .into_iter()
        .find(|path| path.join("Network/Cookies").is_file() || path.join("Cookies").is_file())?;
    Some(BrowserProfile {
        browser: CookiesBrowser::Opera,
        name: "Default".to_owned(),
        path,
        default: true,
    })
}

type IniSection = (String, Vec<(String, String)>);

/// An INI file's sections, in order, with their keys.
fn parse_ini(text: &str) -> Vec<IniSection> {
    let mut sections: Vec<IniSection> = Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            sections.push((name.to_owned(), Vec::new()));
        } else if let (Some((key, value)), Some((_, keys))) =
            (line.split_once('='), sections.last_mut())
        {
            keys.push((key.trim().to_owned(), value.trim().to_owned()));
        }
    }
    sections
}

fn value<'a>(keys: &'a [(String, String)], key: &str) -> Option<&'a str> {
    keys.iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(key))
        .map(|(_, value)| value.as_str())
}

/// `base` with a relative path whose parts are separated by `/` or `\`, joined one part at a time so the result uses
/// the system's separator throughout.
fn join_parts(base: &Path, relative: &str) -> PathBuf {
    relative
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .fold(base.to_path_buf(), |path, part| path.join(part))
}

/// `Profiles/abc.default` and `Profiles\abc.default` name the same folder.
fn normalize_ini_path(path: &str) -> String {
    path.replace('\\', "/")
}

/// A cookie as far as Tsundoku reads it: where it's from, its name, when it was last sent, and optional container ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CookieUse {
    pub host: String,
    pub name: String,
    /// Seconds since 1970.
    pub last_used: i64,
    /// Firefox/Zen container ID (`userContextId`), or `None` for non-container / Chromium cookies.
    pub context_id: Option<u32>,
}

/// The profile's cookies for `domains` and their subdomains: names, last uses, and container IDs only.
pub fn cookie_uses(profile: &BrowserProfile, domains: &[String]) -> io::Result<Vec<CookieUse>> {
    let database = profile
        .cookie_database()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no cookie database"))?;
    let copy = DatabaseCopy::new(&database)?;
    let connection = Connection::open(&copy.path).map_err(io::Error::other)?;
    let is_firefox = profile.browser.is_firefox_family();
    let has_origin_attrs = is_firefox
        && connection
            .prepare("SELECT originAttributes FROM moz_cookies LIMIT 0")
            .is_ok();
    let (query, offset) = if is_firefox && has_origin_attrs {
        (
            "SELECT host, name, lastAccessed, originAttributes FROM moz_cookies",
            0,
        )
    } else if is_firefox {
        ("SELECT host, name, lastAccessed, '' FROM moz_cookies", 0)
    } else {
        (
            "SELECT host_key, name, last_access_utc, '' FROM cookies",
            CHROMIUM_EPOCH_OFFSET_SECONDS,
        )
    };
    let mut statement = connection.prepare(query).map_err(io::Error::other)?;
    let rows = statement
        .query_map([], |row| {
            let origin_attrs: String = row.get(3)?;
            Ok((
                CookieUse {
                    host: row.get(0)?,
                    name: row.get(1)?,
                    last_used: row.get::<_, i64>(2)? / 1_000_000 - offset,
                    context_id: if is_firefox {
                        context_id_from_origin_attributes(&origin_attrs)
                    } else {
                        None
                    },
                },
                origin_attrs,
            ))
        })
        .map_err(io::Error::other)?;
    let mut uses = Vec::new();
    for row in rows {
        let (cookie, origin_attrs) = row.map_err(io::Error::other)?;
        if is_firefox && is_partitioned(&origin_attrs) {
            continue;
        }
        if domains
            .iter()
            .any(|domain| sites::on_domain(&cookie.host, domain))
        {
            uses.push(cookie);
        }
    }
    Ok(uses)
}

/// A temporary copy of a cookie database with its write-ahead log, deleted when dropped. Opening it read-write lets
/// SQLite apply the log, which holds the browser's latest sign-ins.
struct DatabaseCopy {
    path: PathBuf,
}

impl DatabaseCopy {
    fn new(database: &Path) -> io::Result<Self> {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let name = format!(
            "tsundoku-cookies-{}-{}.sqlite",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        );
        let copy = Self {
            path: std::env::temp_dir().join(name),
        };
        fs::copy(database, &copy.path)?;
        for suffix in ["-wal", "-shm"] {
            let side = with_suffix(database, suffix);
            if side.is_file() {
                fs::copy(side, with_suffix(&copy.path, suffix))?;
            }
        }
        Ok(copy)
    }
}

impl Drop for DatabaseCopy {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm"] {
            let _ = fs::remove_file(with_suffix(&self.path, suffix));
        }
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// When a profile last used a sign-in cookie of `site`, if it holds one.
pub fn signed_in_since(uses: &[CookieUse], site: &SignInSite) -> Option<i64> {
    uses.iter()
        .filter(|cookie| site.cookies.contains(&cookie.name.as_str()))
        .filter(|cookie| {
            site.domains
                .iter()
                .any(|domain| sites::on_domain(&cookie.host, domain))
        })
        .map(|cookie| cookie.last_used)
        .max()
}

/// A browser's name (as reported by the browser helper, e.g. "Zen", "Firefox", "Chrome") mapped to `CookiesBrowser`.
pub fn browser_named(name: &str) -> Option<CookiesBrowser> {
    match name.trim().to_ascii_lowercase().as_str() {
        "firefox" => Some(CookiesBrowser::Firefox),
        "zen" => Some(CookiesBrowser::Zen),
        "librewolf" => Some(CookiesBrowser::LibreWolf),
        "floorp" => Some(CookiesBrowser::Floorp),
        "waterfox" => Some(CookiesBrowser::Waterfox),
        "chrome" => Some(CookiesBrowser::Chrome),
        "edge" => Some(CookiesBrowser::Edge),
        "brave" => Some(CookiesBrowser::Brave),
        "opera" => Some(CookiesBrowser::Opera),
        "vivaldi" => Some(CookiesBrowser::Vivaldi),
        "chromium" => Some(CookiesBrowser::Chromium),
        "dia" => Some(CookiesBrowser::Dia),
        _ => None,
    }
}

/// Reads the `Cookie` header value for `url` from a Firefox-family profile's `cookies.sqlite`, matching
/// `source` (`browser`, `profile`, and container `store_id`), or falling back to `browser_name` when `source` does
/// not name a browser. Returns `None` for Chromium browsers or when no matching cookies are found. Never logs values.
pub fn firefox_cookie_header_for_source(
    url: &str,
    browser_name: Option<&str>,
    source: Option<&CookieSource>,
) -> Option<String> {
    let source_browser = source.and_then(|s| s.browser);
    let only = match source_browser.or_else(|| browser_name.and_then(browser_named)) {
        Some(browser) if !browser.is_firefox_family() => return None,
        other => other,
    };
    let parsed = Url::parse(url).ok()?;
    let host = parsed.host_str()?;
    let profiles = BrowserRoots::of_this_user()
        .map(|roots| find_profiles(&roots))
        .unwrap_or_default();
    let mut candidates: Vec<&BrowserProfile> = profiles
        .iter()
        .filter(|profile| {
            profile.browser.is_firefox_family()
                && only.is_none_or(|wanted| profile.browser == wanted)
        })
        .collect();
    // Prefer the default profile first.
    candidates.sort_by_key(|profile| !profile.default);
    let best = source
        .and_then(|s| s.profile.as_deref())
        .and_then(|wanted_profile| find_matching_profile(&candidates, wanted_profile))
        .or_else(|| {
            let domains = vec![host.to_owned()];
            let site = sites::sign_in_site(url);
            candidates
                .iter()
                .filter_map(|profile| {
                    let uses = cookie_uses(profile, &domains).ok()?;
                    let score = match site {
                        Some(site) => signed_in_since(&uses, site),
                        None => uses.iter().map(|cookie| cookie.last_used).max(),
                    }?;
                    Some((score, *profile))
                })
                .max_by_key(|(score, _)| *score)
                .map(|(_, profile)| profile)
                .or_else(|| candidates.first().copied())
        })?;
    let database = best.cookie_database()?;
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64);
    let store_id = source.and_then(|s| s.container.as_deref());
    firefox_cookie_header_from_db(&database, &parsed, store_id, now_secs)
}

/// Legacy container-only helper; delegates to `firefox_cookie_header_for_source`.
pub fn firefox_cookie_header(
    url: &str,
    browser_name: Option<&str>,
    store_id: Option<&str>,
) -> Option<String> {
    let source = CookieSource::from_container(store_id);
    firefox_cookie_header_for_source(url, browser_name, source.as_ref())
}

/// Reads matching cookies for `url` from a Firefox-family `cookies.sqlite` file at `database`.
pub(crate) fn firefox_cookie_header_from_db(
    database: &Path,
    url: &Url,
    store_id: Option<&str>,
    now_secs: i64,
) -> Option<String> {
    let host = url.host_str()?.to_ascii_lowercase();
    let is_https = url.scheme() == "https";
    let req_path = if url.path().is_empty() {
        "/"
    } else {
        url.path()
    };
    let wanted_context = firefox_container_id(store_id);

    let copy = DatabaseCopy::new(database).ok()?;
    let connection = Connection::open(&copy.path).ok()?;
    let mut statement = connection
        .prepare(
            "SELECT name, value, host, path, expiry, isSecure, originAttributes FROM moz_cookies",
        )
        .ok()?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, bool>(5)?,
                row.get::<_, String>(6)?,
            ))
        })
        .ok()?;

    let mut pairs = Vec::new();
    for row in rows.flatten() {
        let (name, value, cookie_host, cookie_path, expiry, is_secure, origin_attrs) = row;
        if name.is_empty() {
            continue;
        }
        if is_secure && !is_https {
            continue;
        }
        if expiry > 0 && expiry <= now_secs {
            continue;
        }
        if !cookie_host_matches(&host, &cookie_host) {
            continue;
        }
        if !cookie_path_matches(req_path, &cookie_path) {
            continue;
        }
        if !container_matches(&origin_attrs, wanted_context) {
            continue;
        }
        pairs.push(format!("{name}={value}"));
    }
    (!pairs.is_empty()).then(|| pairs.join("; "))
}

fn firefox_container_id(store_id: Option<&str>) -> Option<u32> {
    store_id
        .and_then(|id| id.strip_prefix("firefox-container-"))
        .and_then(|num| num.parse().ok())
        .filter(|num| *num > 0)
}

fn context_id_from_origin_attributes(origin_attrs: &str) -> Option<u32> {
    origin_attrs
        .trim_start_matches('^')
        .split('&')
        .find_map(|part| part.strip_prefix("userContextId="))
        .and_then(|num| num.parse::<u32>().ok())
        .filter(|num| *num > 0)
}

fn is_partitioned(origin_attrs: &str) -> bool {
    origin_attrs.contains("partitionKey=")
}

fn container_matches(origin_attrs: &str, wanted_context: Option<u32>) -> bool {
    if is_partitioned(origin_attrs) {
        return false;
    }
    let found = context_id_from_origin_attributes(origin_attrs);
    match wanted_context {
        Some(wanted) => found == Some(wanted),
        None => found.is_none(),
    }
}

/// Reads containers from a Firefox/Zen profile's `containers.json`.
/// Always prepends `"No Container"` (`firefox-default`) when at least one container exists.
pub fn read_containers(profile_path: &Path) -> Vec<BrowserContainer> {
    read_containers_and_private(profile_path).0
}

fn read_containers_and_private(profile_path: &Path) -> (Vec<BrowserContainer>, HashSet<u32>) {
    let mut private_ids = HashSet::new();
    let Ok(text) = fs::read_to_string(profile_path.join("containers.json")) else {
        return (Vec::new(), private_ids);
    };
    let Ok(parsed) = serde_json::from_str::<Value>(&text) else {
        return (Vec::new(), private_ids);
    };
    let Some(identities) = parsed.get("identities").and_then(Value::as_array) else {
        return (Vec::new(), private_ids);
    };

    let mut found = Vec::new();
    for entry in identities {
        let Some(id) = entry
            .get("userContextId")
            .and_then(Value::as_u64)
            .and_then(|raw| u32::try_from(raw).ok())
            .filter(|id| *id > 0)
        else {
            continue;
        };
        let raw_name = entry
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let explicit_private = entry.get("public").and_then(Value::as_bool) == Some(false)
            || raw_name.is_some_and(|name| name.starts_with("userContextIdInternal."))
            || id == u32::MAX;
        if explicit_private {
            private_ids.insert(id);
            continue;
        }

        let l10n_id = entry.get("l10nId").and_then(Value::as_str);
        let l10n_legacy = entry.get("l10nID").and_then(Value::as_str);

        let l10n_suffix = l10n_id
            .and_then(|s| s.strip_prefix("user-context-"))
            .filter(|s| !s.is_empty());
        let legacy_label = l10n_legacy
            .and_then(|s| s.strip_prefix("userContext"))
            .and_then(|s| s.strip_suffix(".label"))
            .filter(|s| !s.is_empty());

        let name = if let Some(explicit) = raw_name {
            explicit.to_owned()
        } else if let Some(suffix) = l10n_suffix {
            title_case_token(suffix)
        } else if let Some(label) = legacy_label {
            label.to_owned()
        } else {
            match id {
                1 => "Personal".to_owned(),
                2 => "Work".to_owned(),
                3 => "Banking".to_owned(),
                4 => "Shopping".to_owned(),
                other => format!("Container {other}"),
            }
        };

        let tool_arg = if let Some(explicit) = raw_name {
            (!explicit.contains(':')).then(|| explicit.to_owned())
        } else if let Some(suffix) = l10n_suffix {
            (!suffix.contains(':')).then(|| suffix.to_owned())
        } else {
            legacy_label
                .filter(|label| !label.contains(':'))
                .map(str::to_owned)
        };

        let color = entry
            .get("color")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .map(str::to_owned);

        found.push(BrowserContainer {
            store_id: container_store_id(Some(id)),
            name,
            color,
            tool_arg,
        });
    }

    // Clear colliding case-insensitive `tool_arg` names so tools use an exact exported cookie jar instead.
    let mut arg_counts: HashMap<String, usize> = HashMap::new();
    for container in &found {
        if let Some(arg) = container.tool_arg.as_deref() {
            *arg_counts.entry(arg.to_ascii_lowercase()).or_default() += 1;
        }
    }
    for container in &mut found {
        if let Some(arg) = container.tool_arg.as_deref()
            && arg_counts
                .get(&arg.to_ascii_lowercase())
                .copied()
                .unwrap_or(0)
                > 1
        {
            container.tool_arg = None;
        }
    }

    if found.is_empty() {
        return (Vec::new(), private_ids);
    }

    let mut result = Vec::with_capacity(found.len() + 1);
    result.push(BrowserContainer {
        store_id: DEFAULT_CONTAINER_STORE_ID.to_owned(),
        name: "No Container".to_owned(),
        color: None,
        tool_arg: Some("none".to_owned()),
    });
    result.extend(found);
    (result, private_ids)
}

/// Discovers containers for a Firefox-family profile from `containers.json`, supplemented by any non-private,
/// non-partitioned `userContextId` present in `moz_cookies` (e.g. profiles whose container metadata wasn't synced yet).
pub fn profile_containers(profile: &BrowserProfile) -> Vec<BrowserContainer> {
    if !profile.browser.is_firefox_family() {
        return Vec::new();
    }
    let (mut containers, private_ids) = read_containers_and_private(&profile.path);
    let mut seen: HashSet<String> = containers.iter().map(|c| c.store_id.clone()).collect();
    let mut extra_ids = Vec::new();
    for id in database_container_ids(profile) {
        if private_ids.contains(&id) {
            continue;
        }
        let store_id = container_store_id(Some(id));
        if seen.insert(store_id) {
            extra_ids.push(id);
        }
    }
    extra_ids.sort_unstable();
    if !extra_ids.is_empty() {
        if containers.is_empty() {
            containers.push(BrowserContainer {
                store_id: DEFAULT_CONTAINER_STORE_ID.to_owned(),
                name: "No Container".to_owned(),
                color: None,
                tool_arg: Some("none".to_owned()),
            });
        }
        for id in extra_ids {
            containers.push(BrowserContainer {
                store_id: container_store_id(Some(id)),
                name: format!("Container {id}"),
                color: None,
                tool_arg: None,
            });
        }
    }
    containers
}

fn database_container_ids(profile: &BrowserProfile) -> Vec<u32> {
    let Some(database) = profile.cookie_database() else {
        return Vec::new();
    };
    let Ok(copy) = DatabaseCopy::new(&database) else {
        return Vec::new();
    };
    let Ok(connection) = Connection::open(&copy.path) else {
        return Vec::new();
    };
    let Ok(mut statement) = connection.prepare(
        "SELECT DISTINCT originAttributes FROM moz_cookies WHERE originAttributes LIKE '%userContextId=%'",
    ) else {
        return Vec::new();
    };
    let Ok(rows) = statement.query_map([], |row| row.get::<_, String>(0)) else {
        return Vec::new();
    };
    rows.flatten()
        .filter(|attrs| !is_partitioned(attrs))
        .filter_map(|attrs| context_id_from_origin_attributes(&attrs))
        .collect()
}

fn title_case_token(token: &str) -> String {
    token
        .split(['-', '_'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => {
                    let mut out = String::new();
                    out.extend(first.to_uppercase());
                    out.push_str(&chars.as_str().to_ascii_lowercase());
                    out
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Built-in multi-site sign-ins formatted as selectable `DiscoveredCookieSource` entries (`CookiesBrowser::Tsundoku`).
pub fn built_in_cookie_sources(sign_ins: &[SiteSignIn]) -> Vec<DiscoveredCookieSource> {
    sign_ins
        .iter()
        .map(|entry| {
            let profile_name = if entry.label.eq_ignore_ascii_case(&entry.site) {
                entry.site.clone()
            } else {
                format!("{} ({})", entry.label, entry.site)
            };
            DiscoveredCookieSource {
                source: CookieSource {
                    browser: Some(CookiesBrowser::Tsundoku),
                    profile: Some(entry.id.clone()),
                    container: None,
                },
                profile_name,
                container_name: None,
                container_color: None,
                is_default_profile: false,
            }
        })
        .collect()
}

/// All discovered built-in site sign-ins and `(Browser, Profile, optional Container)` sources on this PC.
pub fn available_cookie_sources() -> Vec<DiscoveredCookieSource> {
    let started = debug_log::verbose().then(Instant::now);
    let mut discovered = built_in_cookie_sources(&site_accounts::list());
    let profiles = BrowserRoots::of_this_user()
        .map(|roots| find_profiles(&roots))
        .unwrap_or_default();
    discovered.extend(available_cookie_sources_in(&profiles));
    if let Some(started) = started {
        debug_log::write_verbose(
            Area::Browser,
            format_args!(
                "Scanned {} browser profiles -> {} cookie sources in {}",
                profiles.len(),
                discovered.len(),
                debug_log::format_elapsed(started.elapsed())
            ),
        );
    }
    discovered
}

/// Discovered cookie sources built from `profiles` without deduplicating containers across distinct profiles or
/// browsers.
pub fn available_cookie_sources_in(profiles: &[BrowserProfile]) -> Vec<DiscoveredCookieSource> {
    let mut name_counts: HashMap<(CookiesBrowser, String), usize> = HashMap::new();
    for profile in profiles {
        *name_counts
            .entry((profile.browser, profile.name.to_ascii_lowercase()))
            .or_default() += 1;
    }

    let mut sorted: Vec<&BrowserProfile> = profiles.iter().collect();
    sorted.sort_by(|a, b| {
        b.browser
            .is_firefox_family()
            .cmp(&a.browser.is_firefox_family())
            .then_with(|| a.browser.display_name().cmp(b.browser.display_name()))
            .then_with(|| b.default.cmp(&a.default))
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
            .then_with(|| a.id().cmp(&b.id()))
    });

    let mut sources: Vec<DiscoveredCookieSource> = Vec::new();
    for profile in sorted {
        // The extension answers for the browser, whichever profile it's in.
        if extension_sign_ins::answers_for(profile.browser) {
            let source = CookieSource {
                browser: Some(profile.browser),
                ..CookieSource::default()
            };
            if !sources.iter().any(|listed| listed.source == source) {
                sources.push(DiscoveredCookieSource {
                    source,
                    profile_name: String::new(),
                    container_name: None,
                    container_color: None,
                    is_default_profile: true,
                });
            }
            continue;
        }
        let profile_id = profile.id();
        let count = name_counts
            .get(&(profile.browser, profile.name.to_ascii_lowercase()))
            .copied()
            .unwrap_or(1);
        let profile_name = if count > 1 && profile_id != profile.name {
            format!("{} ({profile_id})", profile.name)
        } else {
            profile.name.clone()
        };
        let containers = profile_containers(profile);
        if containers.is_empty() {
            sources.push(DiscoveredCookieSource {
                source: CookieSource {
                    browser: Some(profile.browser),
                    profile: Some(profile_id),
                    container: None,
                },
                profile_name,
                container_name: None,
                container_color: None,
                is_default_profile: profile.default,
            });
        } else {
            for container in containers {
                sources.push(DiscoveredCookieSource {
                    source: CookieSource {
                        browser: Some(profile.browser),
                        profile: Some(profile_id.clone()),
                        container: Some(container.store_id),
                    },
                    profile_name: profile_name.clone(),
                    container_name: Some(container.name),
                    container_color: container.color,
                    is_default_profile: profile.default,
                });
            }
        }
    }
    sources
}

/// Writes an ephemeral Netscape HTTP Cookie File for `context_id` from `profile`'s `moz_cookies` database.
fn export_firefox_netscape_cookies(
    profile: &BrowserProfile,
    context_id: Option<u32>,
    now_secs: i64,
) -> Option<Arc<TempCookieFile>> {
    let database = profile.cookie_database()?;
    export_firefox_netscape_cookies_from_db(&database, context_id, now_secs)
}

pub(crate) fn export_firefox_netscape_cookies_from_db(
    database: &Path,
    context_id: Option<u32>,
    now_secs: i64,
) -> Option<Arc<TempCookieFile>> {
    let copy = DatabaseCopy::new(database).ok()?;
    let connection = Connection::open(&copy.path).ok()?;
    let has_origin_attrs = connection
        .prepare("SELECT originAttributes FROM moz_cookies LIMIT 0")
        .is_ok();
    let sql = if has_origin_attrs {
        "SELECT host, isSecure, path, expiry, name, value, originAttributes FROM moz_cookies"
    } else {
        "SELECT host, isSecure, path, expiry, name, value, '' FROM moz_cookies"
    };
    let mut statement = connection.prepare(sql).ok()?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, bool>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
            ))
        })
        .ok()?;

    let mut out = String::from("# Netscape HTTP Cookie File\n");
    for row in rows.flatten() {
        let (host, is_secure, path, expiry, name, value, origin_attrs) = row;
        if name.is_empty()
            || !container_matches(&origin_attrs, context_id)
            || (expiry > 0 && expiry <= now_secs)
        {
            continue;
        }
        if [host.as_str(), path.as_str(), name.as_str(), value.as_str()]
            .iter()
            .any(|field| field.contains(['\r', '\n', '\t']))
        {
            continue;
        }
        let include_subdomains = if host.starts_with('.') {
            "TRUE"
        } else {
            "FALSE"
        };
        let secure = if is_secure { "TRUE" } else { "FALSE" };
        let path_val = if path.is_empty() { "/" } else { path.as_str() };
        let expiry_val = expiry.max(0);
        out.push_str(&format!(
            "{host}\t{include_subdomains}\t{path_val}\t{secure}\t{expiry_val}\t{name}\t{value}\n"
        ));
    }

    let file_name = format!(
        "tsundoku-cookies-jar-{}-{}.txt",
        std::process::id(),
        COOKIE_JAR_COUNT.fetch_add(1, Ordering::Relaxed)
    );
    let path = std::env::temp_dir().join(file_name);
    fs::write(&path, out).ok()?;
    Some(Arc::new(TempCookieFile { path }))
}

fn cookie_host_matches(request_host: &str, cookie_host: &str) -> bool {
    let cookie_host = cookie_host.trim().to_ascii_lowercase();
    if let Some(domain) = cookie_host.strip_prefix('.') {
        request_host == domain || request_host.ends_with(&format!(".{domain}"))
    } else {
        request_host == cookie_host
    }
}

fn cookie_path_matches(request_path: &str, cookie_path: &str) -> bool {
    let cookie_path = if cookie_path.is_empty() {
        "/"
    } else {
        cookie_path
    };
    if request_path == cookie_path {
        return true;
    }
    if !request_path.starts_with(cookie_path) {
        return false;
    }
    cookie_path.ends_with('/') || request_path.as_bytes().get(cookie_path.len()) == Some(&b'/')
}

fn find_matching_profile<'a>(
    candidates: &[&'a BrowserProfile],
    wanted: &str,
) -> Option<&'a BrowserProfile> {
    let trimmed = wanted.trim();
    if trimmed.is_empty() {
        return None;
    }
    candidates
        .iter()
        .copied()
        .find(|profile| profile.id().eq_ignore_ascii_case(trimmed))
        .or_else(|| {
            candidates
                .iter()
                .copied()
                .find(|profile| profile.name.eq_ignore_ascii_case(trimmed))
        })
}

fn effective_override(lookup: &CookieLookup<'_>, link: &str) -> Option<CookieSource> {
    lookup
        .explicit_source
        .and_then(|source| source.clone().normalized())
        .or_else(|| {
            lookup
                .rule_source
                .and_then(|source| source.clone().normalized())
        })
        .or_else(|| site_cookie_source_for(lookup.site_sources, link))
}

fn freshest_in_candidates<'a>(
    candidates: &[&'a BrowserProfile],
    domains: &[String],
    site: Option<&sites::SignInSite>,
    read: &impl Fn(&BrowserProfile, &[String]) -> io::Result<Vec<CookieUse>>,
) -> Option<(&'a BrowserProfile, Option<u32>)> {
    let mut freshest: Option<(i64, &'a BrowserProfile, Option<u32>)> = None;
    for profile in candidates {
        let Ok(uses) = read(profile, domains) else {
            continue;
        };
        let mut by_container: BTreeMap<Option<u32>, Vec<CookieUse>> = BTreeMap::new();
        for cookie in uses {
            let key = if profile.browser.is_firefox_family() {
                cookie.context_id
            } else {
                None
            };
            by_container.entry(key).or_default().push(cookie);
        }
        for (ctx, ctx_uses) in by_container {
            let Some(score) = (match site {
                Some(known) => signed_in_since(&ctx_uses, known),
                None => ctx_uses.iter().map(|cookie| cookie.last_used).max(),
            }) else {
                continue;
            };
            match freshest {
                Some((best_score, _, _)) if best_score >= score => {}
                _ => freshest = Some((score, *profile, ctx)),
            }
        }
    }
    freshest.map(|(_, profile, ctx)| (profile, ctx))
}

fn fallback_profile_for<'a>(
    candidates: &[&'a BrowserProfile],
    prefer_firefox: bool,
) -> Option<&'a BrowserProfile> {
    if prefer_firefox
        && let Some(firefox) = candidates
            .iter()
            .filter(|profile| profile.browser.is_firefox_family())
            .find(|profile| profile.default)
            .or_else(|| {
                candidates
                    .iter()
                    .find(|profile| profile.browser.is_firefox_family())
            })
            .copied()
    {
        return Some(firefox);
    }
    candidates
        .iter()
        .find(|profile| profile.default)
        .or(candidates.first())
        .copied()
}

/// Chooses the target `(BrowserProfile, optional userContextId, explicit_default_requested)` for `link` using strict
/// precedence: `explicit_source > rule_source > site_sources > Automatic (global_choice)`.
pub fn choose_cookie_target<'a>(
    profiles: &'a [BrowserProfile],
    lookup: &CookieLookup<'_>,
    link: &str,
    read: impl Fn(&BrowserProfile, &[String]) -> io::Result<Vec<CookieUse>>,
) -> Option<(&'a BrowserProfile, Option<u32>, bool)> {
    let domains = sites::cookie_domains(link);
    let site = sites::sign_in_site(link);

    if let Some(override_source) = effective_override(lookup, link) {
        if let Some(wanted_browser) = override_source.browser {
            let candidates: Vec<&BrowserProfile> = profiles
                .iter()
                .filter(|profile| profile.browser == wanted_browser)
                .collect();
            let wanted_ctx = if wanted_browser.is_firefox_family() {
                firefox_container_id(override_source.container.as_deref())
            } else {
                None
            };
            let explicit_default = wanted_browser.is_firefox_family()
                && override_source.container.as_deref() == Some(DEFAULT_CONTAINER_STORE_ID);

            if let Some(wanted_profile) = override_source.profile.as_deref() {
                let matched = find_matching_profile(&candidates, wanted_profile)
                    .or_else(|| fallback_profile_for(&candidates, false))?;
                let ctx = if matched.browser.is_firefox_family() {
                    wanted_ctx
                } else {
                    None
                };
                return Some((matched, ctx, explicit_default));
            }

            let filter_container =
                wanted_browser.is_firefox_family() && override_source.container.is_some();
            if filter_container {
                let freshest = candidates
                    .iter()
                    .filter_map(|profile| {
                        let uses = read(profile, &domains).ok()?;
                        let filtered: Vec<CookieUse> = uses
                            .into_iter()
                            .filter(|cookie| cookie.context_id == wanted_ctx)
                            .collect();
                        let score = match site {
                            Some(known) => signed_in_since(&filtered, known),
                            None => filtered.iter().map(|cookie| cookie.last_used).max(),
                        }?;
                        Some((score, *profile))
                    })
                    .fold(
                        None,
                        |best: Option<(i64, &BrowserProfile)>, (score, profile)| match best {
                            Some((best_score, _)) if best_score >= score => best,
                            _ => Some((score, profile)),
                        },
                    )
                    .map(|(_, profile)| (profile, wanted_ctx, explicit_default));
                return freshest.or_else(|| {
                    fallback_profile_for(&candidates, false)
                        .map(|profile| (profile, wanted_ctx, explicit_default))
                });
            }

            return freshest_in_candidates(&candidates, &domains, site, &read)
                .map(|(profile, ctx)| (profile, ctx, false))
                .or_else(|| {
                    fallback_profile_for(&candidates, false).map(|profile| (profile, None, false))
                });
        }

        // Legacy container-only override (e.g. from older settings/migration): respect global browser selection.
        let choice = lookup.global_choice?;
        let only = (choice != CookiesBrowser::Automatic).then_some(choice);
        let candidates: Vec<&BrowserProfile> = profiles
            .iter()
            .filter(|profile| match only {
                Some(browser) => profile.browser == browser,
                None => profile.browser != CookiesBrowser::Dia,
            })
            .collect();
        let wanted_ctx = firefox_container_id(override_source.container.as_deref());
        let explicit_default =
            override_source.container.as_deref() == Some(DEFAULT_CONTAINER_STORE_ID);
        let freshest = candidates
            .iter()
            .filter_map(|profile| {
                let uses = read(profile, &domains).ok()?;
                let filtered: Vec<CookieUse> = uses
                    .into_iter()
                    .filter(|cookie| {
                        !profile.browser.is_firefox_family() || cookie.context_id == wanted_ctx
                    })
                    .collect();
                let score = match site {
                    Some(known) => signed_in_since(&filtered, known),
                    None => filtered.iter().map(|cookie| cookie.last_used).max(),
                }?;
                Some((score, *profile))
            })
            .fold(
                None,
                |best: Option<(i64, &BrowserProfile)>, (score, profile)| match best {
                    Some((best_score, _)) if best_score >= score => best,
                    _ => Some((score, profile)),
                },
            )
            .map(|(_, profile)| {
                let ctx = if profile.browser.is_firefox_family() {
                    wanted_ctx
                } else {
                    None
                };
                (profile, ctx, explicit_default)
            });

        return freshest.or_else(|| {
            fallback_profile_for(&candidates, true).map(|profile| {
                let ctx = if profile.browser.is_firefox_family() {
                    wanted_ctx
                } else {
                    None
                };
                (profile, ctx, explicit_default)
            })
        });
    }

    let choice = lookup.global_choice?;
    let only = (choice != CookiesBrowser::Automatic).then_some(choice);
    let candidates: Vec<&BrowserProfile> = profiles
        .iter()
        .filter(|profile| match only {
            Some(browser) => profile.browser == browser,
            // Only read through its extension, once it's picked.
            None => profile.browser != CookiesBrowser::Dia,
        })
        .collect();

    freshest_in_candidates(&candidates, &domains, site, &read)
        .map(|(profile, ctx)| (profile, ctx, false))
        .or_else(|| {
            only?;
            fallback_profile_for(&candidates, false).map(|profile| (profile, None, false))
        })
}

/// Legacy single-browser container chooser wrapper kept for unit tests.
pub fn choose_profile_and_container<'a>(
    profiles: &'a [BrowserProfile],
    only: Option<CookiesBrowser>,
    explicit_container: Option<&str>,
    site_containers: &HashMap<String, String>,
    link: &str,
    read: impl Fn(&BrowserProfile, &[String]) -> io::Result<Vec<CookieUse>>,
) -> Option<(&'a BrowserProfile, Option<u32>)> {
    let explicit = CookieSource::from_container(explicit_container);
    let site_sources: HashMap<String, CookieSource> = site_containers
        .iter()
        .filter_map(|(k, v)| Some((k.clone(), CookieSource::from_container(Some(v))?)))
        .collect();
    let lookup = CookieLookup {
        global_choice: Some(only.unwrap_or(CookiesBrowser::Automatic)),
        site_sources: &site_sources,
        rule_source: None,
        explicit_source: explicit.as_ref(),
    };
    choose_cookie_target(profiles, &lookup, link, read).map(|(profile, ctx, _)| (profile, ctx))
}

/// Legacy single-profile chooser helper kept for callers/tests without container overrides.
pub fn choose_profile<'a>(
    profiles: &'a [BrowserProfile],
    only: Option<CookiesBrowser>,
    link: &str,
    read: impl Fn(&BrowserProfile, &[String]) -> io::Result<Vec<CookieUse>>,
) -> Option<&'a BrowserProfile> {
    choose_profile_and_container(profiles, only, None, &HashMap::new(), link, read)
        .map(|(profile, _)| profile)
}

fn attribution_for(profile: &BrowserProfile, context_id: Option<u32>) -> CookieAttribution {
    let profile_id = profile.id();
    if !profile.browser.is_firefox_family() {
        return CookieAttribution {
            source: CookieSource {
                browser: Some(profile.browser),
                profile: Some(profile_id),
                container: None,
            },
            profile_name: profile.name.clone(),
            container_name: None,
            container_color: None,
        };
    }
    let containers = profile_containers(profile);
    let store_id = context_id
        .map(|id| container_store_id(Some(id)))
        .or_else(|| (!containers.is_empty()).then(|| DEFAULT_CONTAINER_STORE_ID.to_owned()));
    let matched = store_id
        .as_deref()
        .and_then(|wanted| containers.iter().find(|c| c.store_id == wanted));
    let container_name = matched
        .map(|c| c.name.clone())
        .or_else(|| context_id.map(|id| format!("Container {id}")));
    let container_color = matched.and_then(|c| c.color.clone());
    CookieAttribution {
        source: CookieSource {
            browser: Some(profile.browser),
            profile: Some(profile_id),
            container: store_id,
        },
        profile_name: profile.name.clone(),
        container_name,
        container_color,
    }
}

fn cookie_auth_for(
    profile: &BrowserProfile,
    context_id: Option<u32>,
    explicit_default_requested: bool,
) -> Option<CookieAuth> {
    if !profile.browser.is_firefox_family() {
        return Some(CookieAuth::from_browser(profile.cookies_arg()));
    }
    let containers = profile_containers(profile);
    let Some(ctx_id) = context_id else {
        let isolate_default = explicit_default_requested || !containers.is_empty();
        return Some(CookieAuth::from_browser(if isolate_default {
            format!("{}::none", profile.cookies_arg())
        } else {
            profile.cookies_arg()
        }));
    };
    let store_id = container_store_id(Some(ctx_id));
    if let Some(arg) = containers
        .into_iter()
        .find(|container| container.store_id == store_id)
        .and_then(|container| container.tool_arg)
    {
        return Some(CookieAuth::from_browser(format!(
            "{}::{arg}",
            profile.cookies_arg()
        )));
    }
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64);
    export_firefox_netscape_cookies(profile, Some(ctx_id), now_secs)
        .map(CookieAuth::NetscapeFile)
        .or_else(|| Some(CookieAuth::from_browser(profile.cookies_arg())))
}

fn site_sign_in_attribution(entry: &SiteSignIn) -> CookieAttribution {
    CookieAttribution {
        source: CookieSource {
            browser: Some(CookiesBrowser::Tsundoku),
            profile: Some(entry.id.clone()),
            container: None,
        },
        profile_name: if entry.label.eq_ignore_ascii_case(&entry.site) {
            entry.site.clone()
        } else {
            format!("{} ({})", entry.label, entry.site)
        },
        container_name: None,
        container_color: None,
    }
}

/// The browser picked for `link` whose sign-in only Tsundoku's extension in it can give (`extension_sign_ins`), if it's
/// one of those: the one its own source names, or Settings' when no sign-in of Tsundoku's own comes before it.
/// Automatic never asks one, nor does a link to Pixiv or Fanbox, which are read with Tsundoku's own sign-in.
pub fn asked_browser(lookup: &CookieLookup<'_>, link: &str) -> Option<CookiesBrowser> {
    if sites::host(link).is_some_and(|host| {
        ["pixiv.net", "fanbox.cc"]
            .iter()
            .any(|own| sites::on_domain(&host, own))
    }) {
        return None;
    }
    let picked = match effective_override(lookup, link) {
        Some(source) => source.browser,
        None if site_accounts::has_for_link(link) => None,
        None => lookup.global_choice,
    };
    picked.filter(|browser| extension_sign_ins::answers_for(*browser))
}

/// The browser `link` waits for: picked for it, and closed (`asked_browser`).
pub fn closed_browser(lookup: &CookieLookup<'_>, link: &str) -> Option<CookiesBrowser> {
    asked_browser(lookup, link).filter(|browser| !extension_sign_ins::is_open(*browser))
}

/// Resolves both `CookieAuth` and visible `CookieAttribution` for `link` using strict precedence:
/// `explicit_source > rule_source > site_sources > Built-In Site Sign-In > Automatic (global_choice)`.
pub fn resolve_cookies(lookup: &CookieLookup<'_>, link: &str) -> Option<ResolvedCookies> {
    if let Some(browser) = asked_browser(lookup, link) {
        let auth = extension_sign_ins::auth_for(browser, link);
        debug_log::write(
            Area::Browser,
            format_args!(
                "Asked {} for its sign-in to {}: {}",
                browser.display_name(),
                sites::host(link).unwrap_or_else(|| "link".to_owned()),
                if auth.is_some() { "found" } else { "none" }
            ),
        );
        return Some(ResolvedCookies {
            auth: auth?,
            attribution: Some(CookieAttribution {
                source: CookieSource {
                    browser: Some(browser),
                    ..CookieSource::default()
                },
                profile_name: String::new(),
                container_name: None,
                container_color: None,
            }),
        });
    }
    let started = debug_log::writing().then(Instant::now);
    let trace_profiles = debug_log::verbose();
    let profiles = BrowserRoots::of_this_user()
        .map(|roots| find_profiles(&roots))
        .unwrap_or_default();
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64);
    let resolved = resolve_cookies_with(
        &profiles,
        lookup,
        link,
        |profile, domains| {
            let probe_start = trace_profiles.then(Instant::now);
            let result = cookie_uses(profile, domains);
            if let Some(probe_start) = probe_start {
                let outcome = match &result {
                    Ok(uses) if uses.is_empty() => "no matching cookies".to_owned(),
                    Ok(uses) => format!("{} cookie matches", uses.len()),
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        "cookie DB locked".to_owned()
                    }
                    Err(_) => "cookie DB unreadable/locked".to_owned(),
                };
                debug_log::write_verbose(
                    Area::Browser,
                    format_args!(
                        "Probe {} ({}): {} in {}",
                        profile.browser.display_name(),
                        profile.name,
                        outcome,
                        debug_log::format_elapsed(probe_start.elapsed())
                    ),
                );
            }
            result
        },
        |id| site_accounts::export_temp_jar_by_id(id, now_secs),
        |target_link| site_accounts::export_temp_jar_for_link(target_link, now_secs),
    );
    if let Some(started) = started {
        let host = Url::parse(link)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_else(|| "link".to_owned());
        let picked = match &resolved {
            Some(found) => found
                .attribution
                .as_ref()
                .map(|attr| {
                    if attr.source.browser == Some(CookiesBrowser::Tsundoku) {
                        format!(
                            "{} ({})",
                            CookiesBrowser::Tsundoku.display_name(),
                            attr.profile_name
                        )
                    } else {
                        match attr.container_name.as_deref() {
                            Some(container) => format!("{} ({container})", attr.profile_name),
                            None => attr.profile_name.clone(),
                        }
                    }
                })
                .unwrap_or_else(|| "browser fallback".to_owned()),
            None => "none".to_owned(),
        };
        debug_log::write(
            Area::Browser,
            format_args!(
                "Cookies for {host}: {picked} ({} profiles scanned in {})",
                profiles.len(),
                debug_log::format_elapsed(started.elapsed())
            ),
        );
    }
    resolved
}

fn resolve_cookies_with(
    profiles: &[BrowserProfile],
    lookup: &CookieLookup<'_>,
    link: &str,
    read: impl Fn(&BrowserProfile, &[String]) -> io::Result<Vec<CookieUse>>,
    export_built_in_by_id: impl Fn(&str) -> Option<(Arc<TempCookieFile>, SiteSignIn)>,
    export_built_in_for_link: impl Fn(&str) -> Option<(Arc<TempCookieFile>, SiteSignIn)>,
) -> Option<ResolvedCookies> {
    if let Some(override_source) = effective_override(lookup, link) {
        if override_source.browser == Some(CookiesBrowser::Tsundoku) {
            let exported = match override_source.profile.as_deref() {
                Some(id) => export_built_in_by_id(id),
                None => export_built_in_for_link(link),
            }?;
            return Some(ResolvedCookies {
                auth: CookieAuth::NetscapeFile(exported.0),
                attribution: Some(site_sign_in_attribution(&exported.1)),
            });
        }
    } else if let Some((jar, meta)) = export_built_in_for_link(link) {
        return Some(ResolvedCookies {
            auth: CookieAuth::NetscapeFile(jar),
            attribution: Some(site_sign_in_attribution(&meta)),
        });
    }

    match choose_cookie_target(profiles, lookup, link, read) {
        Some((profile, ctx, explicit_default)) => {
            let auth = cookie_auth_for(profile, ctx, explicit_default)?;
            let attribution = Some(attribution_for(profile, ctx));
            Some(ResolvedCookies { auth, attribution })
        }
        None => {
            let fallback_browser = effective_override(lookup, link)
                .and_then(|source| source.browser)
                .or_else(|| {
                    lookup
                        .global_choice
                        .filter(|b| *b != CookiesBrowser::Automatic)
                })
                .filter(|browser| browser.known_to_yt_dlp())?;
            Some(ResolvedCookies {
                auth: CookieAuth::from_browser(fallback_browser.yt_dlp_name()),
                attribution: None,
            })
        }
    }
}

#[cfg(test)]
fn resolve_cookies_in(
    profiles: &[BrowserProfile],
    lookup: &CookieLookup<'_>,
    link: &str,
    read: impl Fn(&BrowserProfile, &[String]) -> io::Result<Vec<CookieUse>>,
) -> Option<ResolvedCookies> {
    resolve_cookies_with(profiles, lookup, link, read, |_| None, |_| None)
}

/// Resolves CLI browser cookies (`CookieAuth`) for `link` using unified `CookieLookup` precedence.
pub fn cookies_for_lookup(lookup: &CookieLookup<'_>, link: &str) -> Option<CookieAuth> {
    resolve_cookies(lookup, link).map(|resolved| resolved.auth)
}

/// Resolves browser cookies for `link` without per-site, rule, or per-item overrides.
pub fn cookies_for(choice: Option<CookiesBrowser>, link: &str) -> Option<CookieAuth> {
    let empty = HashMap::new();
    cookies_for_lookup(
        &CookieLookup {
            global_choice: choice,
            site_sources: &empty,
            rule_source: None,
            explicit_source: None,
        },
        link,
    )
}

/// Instagram slow-down check honoring `CookieLookup` precedence (`explicit > rule > site > Automatic`).
pub fn slow_down_if_signed_in_for_lookup(
    error: PreviewError,
    lookup: &CookieLookup<'_>,
    link: &str,
) -> PreviewError {
    slow_down_if(error, link, || {
        sign_in_state_for_lookup(lookup, link) == SignInCookies::SignedIn
    })
}

/// Instagram's "rate-limit reached or login required" (`PreviewError::may_be_slow_down`) is a slow-down when a
/// browser profile (of the chosen browser) is signed in to Instagram, so the download waits and carries on by itself,
/// and stays a sign-in error otherwise. Any other error is returned as it is.
pub fn slow_down_if_signed_in(
    error: PreviewError,
    choice: Option<CookiesBrowser>,
    link: &str,
) -> PreviewError {
    let empty = HashMap::new();
    slow_down_if_signed_in_for_lookup(
        error,
        &CookieLookup {
            global_choice: choice,
            site_sources: &empty,
            rule_source: None,
            explicit_source: None,
        },
        link,
    )
}

fn slow_down_if(error: PreviewError, link: &str, signed_in: impl FnOnce() -> bool) -> PreviewError {
    let on_instagram = sites::paced_site(link) == Some(PacedSite::Instagram);
    if !(on_instagram && error.may_be_slow_down() && signed_in()) {
        return error;
    }
    match error {
        PreviewError::SignInRequired { detail, .. } => PreviewError::too_many_requests(detail),
        other => other,
    }
}

/// Whether the resolved browser/profile/container or built-in sign-in is signed in to `link`'s site.
pub fn sign_in_state_for_lookup(lookup: &CookieLookup<'_>, link: &str) -> SignInCookies {
    if let Some(browser) = asked_browser(lookup, link) {
        return if sites::sign_in_site(link).is_none() {
            SignInCookies::Unknown
        } else if extension_sign_ins::has_sign_in(browser, link) {
            SignInCookies::SignedIn
        } else {
            SignInCookies::NotSignedIn
        };
    }
    let profiles = BrowserRoots::of_this_user()
        .map(|roots| find_profiles(&roots))
        .unwrap_or_default();
    sign_in_state_with(
        &profiles,
        lookup,
        link,
        cookie_uses,
        site_accounts::has_id,
        site_accounts::has_for_link,
    )
}

/// Whether a browser profile (of the chosen browser) is signed in to `link`'s site, for the hint shown when the
/// site asks for a sign-in.
pub fn sign_in_state(choice: Option<CookiesBrowser>, link: &str) -> SignInCookies {
    let empty = HashMap::new();
    sign_in_state_for_lookup(
        &CookieLookup {
            global_choice: choice,
            site_sources: &empty,
            rule_source: None,
            explicit_source: None,
        },
        link,
    )
}

fn sign_in_state_with(
    profiles: &[BrowserProfile],
    lookup: &CookieLookup<'_>,
    link: &str,
    read: impl Fn(&BrowserProfile, &[String]) -> io::Result<Vec<CookieUse>>,
    built_in_has_id: impl Fn(&str) -> bool,
    built_in_has_for_link: impl Fn(&str) -> bool,
) -> SignInCookies {
    let override_source = effective_override(lookup, link);
    if let Some(source) = override_source.as_ref() {
        if source.browser == Some(CookiesBrowser::Tsundoku) {
            let signed = match source.profile.as_deref() {
                Some(id) => built_in_has_id(id),
                None => built_in_has_for_link(link),
            };
            return if signed {
                SignInCookies::SignedIn
            } else {
                SignInCookies::NotSignedIn
            };
        }
    } else if built_in_has_for_link(link) {
        return SignInCookies::SignedIn;
    }

    if override_source.as_ref().and_then(|s| s.browser).is_none() && lookup.global_choice.is_none()
    {
        return SignInCookies::Off;
    }
    let Some(site) = sites::sign_in_site(link) else {
        return SignInCookies::Unknown;
    };
    let domains = sites::cookie_domains(link);

    let (wanted_browser, wanted_profile, wanted_ctx) = if let Some(source) = override_source {
        let browser_filter = match source.browser {
            Some(browser) => Some(browser),
            None => lookup
                .global_choice
                .filter(|choice| *choice != CookiesBrowser::Automatic),
        };
        let ctx_filter = source
            .container
            .as_deref()
            .map(|id| firefox_container_id(Some(id)));
        (browser_filter, source.profile, ctx_filter)
    } else {
        let browser_filter = lookup
            .global_choice
            .filter(|choice| *choice != CookiesBrowser::Automatic);
        (browser_filter, None, None)
    };

    let signed_in = profiles
        .iter()
        .filter(|profile| match wanted_browser {
            Some(browser) => profile.browser == browser,
            None => profile.browser != CookiesBrowser::Dia,
        })
        .filter(|profile| {
            wanted_profile.as_deref().is_none_or(|wanted| {
                profile.id().eq_ignore_ascii_case(wanted)
                    || profile.name.eq_ignore_ascii_case(wanted)
            })
        })
        .filter_map(|profile| read(profile, &domains).ok())
        .any(|uses| {
            let filtered: Vec<CookieUse> = uses
                .into_iter()
                .filter(|cookie| wanted_ctx.is_none_or(|ctx| cookie.context_id == ctx))
                .collect();
            signed_in_since(&filtered, site).is_some()
        });
    if signed_in {
        SignInCookies::SignedIn
    } else {
        SignInCookies::NotSignedIn
    }
}

#[cfg(test)]
fn sign_in_state_among(
    profiles: &[BrowserProfile],
    lookup: &CookieLookup<'_>,
    link: &str,
    read: impl Fn(&BrowserProfile, &[String]) -> io::Result<Vec<CookieUse>>,
) -> SignInCookies {
    sign_in_state_with(profiles, lookup, link, read, |_| false, |_| false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dia_is_asked_through_its_extension_and_never_by_automatic() {
        let none = HashMap::new();
        let dia = CookieSource::from_parts(Some(CookiesBrowser::Dia), None, None);
        let lookup = |global_choice, explicit_source| CookieLookup {
            global_choice,
            site_sources: &none,
            rule_source: None,
            explicit_source,
        };
        let link = "https://example.com/members/1";
        let picked = lookup(Some(CookiesBrowser::Automatic), dia.as_ref());
        assert_eq!(asked_browser(&picked, link), Some(CookiesBrowser::Dia));
        // Nothing asks it here, as when it's closed: what needs it waits, rather than going on without a sign-in.
        assert_eq!(closed_browser(&picked, link), Some(CookiesBrowser::Dia));
        assert_eq!(resolve_cookies(&picked, link), None);
        let in_settings = lookup(Some(CookiesBrowser::Dia), None);
        assert_eq!(asked_browser(&in_settings, link), Some(CookiesBrowser::Dia));
        for own in [
            "https://www.pixiv.net/artworks/1",
            "https://someone.fanbox.cc/posts/1",
        ] {
            assert_eq!(asked_browser(&in_settings, own), None, "{own}");
        }

        let automatic = lookup(Some(CookiesBrowser::Automatic), None);
        assert_eq!(asked_browser(&automatic, link), None);
        let profile = |browser, name: &str| BrowserProfile {
            browser,
            name: name.to_owned(),
            path: PathBuf::from(name),
            default: true,
        };
        let profiles = [
            profile(CookiesBrowser::Dia, "Default"),
            profile(CookiesBrowser::Zen, "Main"),
        ];
        let read = |profile: &BrowserProfile, _: &[String]| {
            Ok(vec![CookieUse {
                host: "example.com".to_owned(),
                name: "sid".to_owned(),
                last_used: if profile.browser == CookiesBrowser::Dia {
                    9
                } else {
                    1
                },
                context_id: None,
            }])
        };
        let (chosen, ..) = choose_cookie_target(&profiles, &automatic, link, read).unwrap();
        assert_eq!(chosen.browser, CookiesBrowser::Zen);

        let listed = available_cookie_sources_in(&profiles[..1]);
        assert_eq!(listed.len(), 1);
        assert_eq!(Some(&listed[0].source), dia.as_ref(), "Dia as a whole");
    }

    #[test]
    fn instagrams_rate_limit_or_login_is_a_slow_down_when_signed_in() {
        let ambiguous = || {
            PreviewError::sign_in(
                "[instagram] abc: Requested content is not available, rate-limit reached or login required. Use --cookies"
                    .to_owned(),
            )
        };
        let post = "https://www.instagram.com/p/abc/";
        assert!(matches!(
            slow_down_if(ambiguous(), post, || true),
            PreviewError::TooManyRequests { .. }
        ));
        assert!(
            matches!(
                slow_down_if(ambiguous(), post, || false),
                PreviewError::SignInRequired { .. }
            ),
            "signed out, it asks for a sign-in"
        );
        let plain = PreviewError::sign_in("login required".to_owned());
        assert!(matches!(
            slow_down_if(plain, post, || true),
            PreviewError::SignInRequired { .. }
        ));
        assert!(
            matches!(
                slow_down_if(ambiguous(), "https://x.com/a/status/1", || true),
                PreviewError::SignInRequired { .. }
            ),
            "Instagram only"
        );
        assert!(matches!(
            slow_down_if(
                PreviewError::Unavailable {
                    detail: String::new()
                },
                post,
                || { panic!("only asked for the ambiguous message") }
            ),
            PreviewError::Unavailable { .. }
        ),);
    }

    fn roots(folder: &Path) -> BrowserRoots {
        BrowserRoots {
            roaming: folder.join("Roaming"),
            local: folder.join("Local"),
        }
    }

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn finds_firefox_family_profiles_and_the_one_an_install_uses() {
        let folder = tempfile::tempdir().unwrap();
        let roots = roots(folder.path());
        let zen = roots.roaming.join("zen");
        write(
            &zen.join("profiles.ini"),
            "[General]\nStartWithLastProfile=1\n\n[Profile1]\nName=Old\nIsRelative=1\nPath=Profiles/old.default\nDefault=1\n\n\
             [Profile0]\nName=Default (release)\nIsRelative=1\nPath=Profiles\\abc.Default (release)\n",
        );
        write(
            &zen.join("installs.ini"),
            "[F0DC299D809B9700]\nDefault=Profiles/abc.Default (release)\nLocked=1\n",
        );
        touch(&zen.join("Profiles/old.default/cookies.sqlite"));
        touch(&zen.join("Profiles/abc.Default (release)/cookies.sqlite"));
        // A profile without cookies is left out.
        write(
            &roots.roaming.join("Mozilla/Firefox/profiles.ini"),
            "[Profile0]\nName=default\nIsRelative=1\nPath=Profiles/x.default\nDefault=1\n",
        );

        let profiles = find_profiles(&roots);
        assert_eq!(profiles.len(), 2);
        let release = profiles
            .iter()
            .find(|p| p.name == "Default (release)")
            .unwrap();
        assert_eq!(release.browser, CookiesBrowser::Zen);
        assert!(release.default);
        assert!(release.path.ends_with("Profiles/abc.Default (release)"));
        assert!(!profiles.iter().find(|p| p.name == "Old").unwrap().default);
        assert!(release.cookies_arg().starts_with("firefox:"));
    }

    #[test]
    fn falls_back_to_the_profile_marked_default() {
        let folder = tempfile::tempdir().unwrap();
        let firefox = folder.path().join("Firefox");
        write(
            &firefox.join("profiles.ini"),
            "[Profile0]\nName=a\nPath=Profiles/a\n[Profile1]\nName=b\nPath=Profiles/b\nDefault=1\n",
        );
        let profiles = firefox_profiles(CookiesBrowser::Firefox, &firefox);
        assert_eq!(
            profiles
                .iter()
                .map(|p| (p.name.as_str(), p.default))
                .collect::<Vec<_>>(),
            [("a", false), ("b", true)]
        );
    }

    #[test]
    fn finds_chromium_profiles_and_the_last_used() {
        let folder = tempfile::tempdir().unwrap();
        let roots = roots(folder.path());
        let user_data = join_parts(&roots.local, "Microsoft/Edge/User Data");
        write(
            &user_data.join("Local State"),
            r#"{"profile":{"last_used":"Profile 1","info_cache":{"Default":{"name":"Personal"},"Profile 1":{"name":"Work"}}}}"#,
        );
        touch(&user_data.join("Default/Network/Cookies"));
        touch(&user_data.join("Profile 1/Network/Cookies"));
        touch(
            &roots
                .roaming
                .join("Opera Software/Opera Stable/Default/Network/Cookies"),
        );

        let profiles = find_profiles(&roots);
        let names: Vec<_> = profiles
            .iter()
            .map(|p| (p.browser, p.name.as_str(), p.default))
            .collect();
        assert_eq!(
            names,
            [
                (CookiesBrowser::Edge, "Personal", false),
                (CookiesBrowser::Edge, "Work", true),
                (CookiesBrowser::Opera, "Default", true),
            ]
        );
        assert_eq!(
            profiles[1].cookies_arg(),
            format!("edge:{}", user_data.join("Profile 1").display())
        );
    }

    fn profile(browser: CookiesBrowser, name: &str, default: bool) -> BrowserProfile {
        BrowserProfile {
            browser,
            name: name.to_owned(),
            path: PathBuf::from(name),
            default,
        }
    }

    fn cookie(host: &str, name: &str, last_used: i64) -> CookieUse {
        CookieUse {
            host: host.to_owned(),
            name: name.to_owned(),
            last_used,
            context_id: None,
        }
    }

    fn container_cookie(host: &str, name: &str, last_used: i64, context_id: u32) -> CookieUse {
        CookieUse {
            host: host.to_owned(),
            name: name.to_owned(),
            last_used,
            context_id: Some(context_id),
        }
    }

    /// Reads made-up cookies: profile "a" visited Instagram signed out lately, "b" signed in earlier.
    fn read(profile: &BrowserProfile, _: &[String]) -> io::Result<Vec<CookieUse>> {
        match profile.name.as_str() {
            "a" => Ok(vec![
                cookie(".instagram.com", "csrftoken", 300),
                cookie(".example.com", "id", 50),
            ]),
            "b" => Ok(vec![
                cookie(".instagram.com", "sessionid", 200),
                cookie("example.com", "id", 40),
            ]),
            _ => Err(io::Error::other("locked")),
        }
    }

    #[test]
    fn chooses_the_profile_signed_in_to_the_site() {
        let profiles = [
            profile(CookiesBrowser::Chrome, "locked", true),
            profile(CookiesBrowser::Firefox, "a", true),
            profile(CookiesBrowser::Zen, "b", false),
        ];
        let chosen =
            |only, link| choose_profile(&profiles, only, link, read).map(|p| p.name.as_str());
        assert_eq!(chosen(None, "https://www.instagram.com/p/1/"), Some("b"));
        // Unknown sites go by the freshest cookie of any name.
        assert_eq!(chosen(None, "https://www.example.com/v/1"), Some("a"));
        // Signed in nowhere: no cookies, unless a browser was picked, then its default profile.
        assert_eq!(chosen(None, "https://x.com/a/status/1"), None);
        assert_eq!(
            chosen(Some(CookiesBrowser::Firefox), "https://x.com/a/status/1"),
            Some("a")
        );
        assert_eq!(
            chosen(Some(CookiesBrowser::Firefox), "https://instagram.com/p/1/"),
            Some("a")
        );
        assert_eq!(
            chosen(Some(CookiesBrowser::Brave), "https://instagram.com/p/1/"),
            None
        );
    }

    #[test]
    fn tells_whether_a_profile_is_signed_in_to_the_site() {
        let profiles = [
            profile(CookiesBrowser::Firefox, "a", true),
            profile(CookiesBrowser::Zen, "b", false),
        ];
        let state = |choice, link| {
            let empty = HashMap::new();
            sign_in_state_among(
                &profiles,
                &CookieLookup {
                    global_choice: Some(choice),
                    site_sources: &empty,
                    rule_source: None,
                    explicit_source: None,
                },
                link,
                read,
            )
        };
        let instagram = "https://www.instagram.com/p/1/";
        assert_eq!(
            state(CookiesBrowser::Automatic, instagram),
            SignInCookies::SignedIn
        );
        assert_eq!(
            state(CookiesBrowser::Zen, instagram),
            SignInCookies::SignedIn
        );
        assert_eq!(
            state(CookiesBrowser::Firefox, instagram),
            SignInCookies::NotSignedIn
        );
        assert_eq!(
            state(CookiesBrowser::Automatic, "https://x.com/a/status/1"),
            SignInCookies::NotSignedIn
        );
        assert_eq!(
            state(CookiesBrowser::Automatic, "https://example.com/v"),
            SignInCookies::Unknown
        );
    }

    #[test]
    fn reads_cookie_names_from_a_copy_of_the_database() {
        let folder = tempfile::tempdir().unwrap();
        let firefox = profile(CookiesBrowser::Firefox, "ff", true);
        let firefox = BrowserProfile {
            path: folder.path().join("ff"),
            ..firefox
        };
        fs::create_dir_all(&firefox.path).unwrap();
        let connection = Connection::open(firefox.path.join("cookies.sqlite")).unwrap();
        connection
            .execute_batch(
                "PRAGMA journal_mode=WAL;
                 CREATE TABLE moz_cookies (host TEXT, name TEXT, value TEXT, lastAccessed INTEGER);
                 INSERT INTO moz_cookies VALUES ('.instagram.com', 'sessionid', 'secret', 1700000000000000);
                 INSERT INTO moz_cookies VALUES ('.youtube.com', 'LOGIN_INFO', 'secret', 1600000000000000);",
            )
            .unwrap();
        // The connection stays open, so the rows are still in the write-ahead log.
        let uses = cookie_uses(&firefox, &["instagram.com".to_owned()]).unwrap();
        assert_eq!(uses, [cookie(".instagram.com", "sessionid", 1_700_000_000)]);
        drop(connection);

        let chrome = BrowserProfile {
            browser: CookiesBrowser::Chrome,
            path: folder.path().join("chrome"),
            ..firefox
        };
        let database = chrome.path.join("Network/Cookies");
        fs::create_dir_all(database.parent().unwrap()).unwrap();
        Connection::open(&database)
            .unwrap()
            .execute_batch(&format!(
                "CREATE TABLE cookies (host_key TEXT, name TEXT, encrypted_value BLOB, last_access_utc INTEGER);
                 INSERT INTO cookies VALUES ('.x.com', 'auth_token', x'00', {});",
                (1_700_000_000 + CHROMIUM_EPOCH_OFFSET_SECONDS) * 1_000_000
            ))
            .unwrap();
        let uses = cookie_uses(&chrome, &["x.com".to_owned()]).unwrap();
        assert_eq!(uses, [cookie(".x.com", "auth_token", 1_700_000_000)]);
    }

    #[test]
    fn reads_firefox_cookie_header_matching_host_path_secure_expiry_and_container() {
        let folder = tempfile::tempdir().unwrap();
        let db = folder.path().join("cookies.sqlite");
        let connection = Connection::open(&db).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE moz_cookies (
                    name TEXT,
                    value TEXT,
                    host TEXT,
                    path TEXT,
                    expiry INTEGER,
                    isSecure INTEGER,
                    originAttributes TEXT
                );
                INSERT INTO moz_cookies VALUES ('exact', 'v1', 'files.example.com', '/dl', 2000, 1, '');
                INSERT INTO moz_cookies VALUES ('sub', 'v2', '.example.com', '/', 0, 0, '');
                INSERT INTO moz_cookies VALUES ('expired', 'v3', '.example.com', '/', 500, 0, '');
                INSERT INTO moz_cookies VALUES ('otherpath', 'v4', '.example.com', '/other', 0, 0, '');
                INSERT INTO moz_cookies VALUES ('work', 'v5', '.example.com', '/', 0, 0, '^userContextId=2');
                INSERT INTO moz_cookies VALUES ('otherhost', 'v6', 'badexample.com', '/', 0, 0, '');",
            )
            .unwrap();
        drop(connection);

        let https = Url::parse("https://files.example.com/dl/file.zip").unwrap();
        assert_eq!(
            firefox_cookie_header_from_db(&db, &https, None, 1000).as_deref(),
            Some("exact=v1; sub=v2")
        );
        assert_eq!(
            firefox_cookie_header_from_db(&db, &https, Some("firefox-default"), 1000).as_deref(),
            Some("exact=v1; sub=v2")
        );
        assert_eq!(
            firefox_cookie_header_from_db(&db, &https, Some("firefox-container-2"), 1000)
                .as_deref(),
            Some("work=v5")
        );

        let http = Url::parse("http://files.example.com/dl/file.zip").unwrap();
        assert_eq!(
            firefox_cookie_header_from_db(&db, &http, None, 1000).as_deref(),
            Some("sub=v2"),
            "secure cookie omitted on http"
        );
        assert_eq!(
            browser_named("Chrome").map(|b| b.is_firefox_family()),
            Some(false)
        );
        assert_eq!(browser_named("Zen"), Some(CookiesBrowser::Zen));
    }

    #[test]
    fn reads_containers_json_including_zen_nameless_and_skips_internal() {
        let folder = tempfile::tempdir().unwrap();
        write(
            &folder.path().join("containers.json"),
            r#"{"version":9,"lastUserContextId":6,"identities":[
                {"userContextId":1,"public":true,"icon":"fingerprint","color":"blue"},
                {"userContextId":2,"public":true,"icon":"briefcase","color":"orange"},
                {"userContextId":5,"public":false,"icon":"","color":"","name":"userContextIdInternal.thumbnail"},
                {"userContextId":4294967295,"public":false,"name":"userContextIdInternal.webextStorageLocal"},
                {"userContextId":6,"public":true,"icon":"chill","color":"pink","name":"R-18"},
                {"userContextId":7,"public":true,"name":"Work: Alt"}
            ]}"#,
        );
        let containers = read_containers(folder.path());
        assert_eq!(
            containers
                .iter()
                .map(|c| (c.store_id.as_str(), c.name.as_str(), c.tool_arg.as_deref()))
                .collect::<Vec<_>>(),
            [
                ("firefox-default", "No Container", Some("none")),
                ("firefox-container-1", "Personal", None),
                ("firefox-container-2", "Work", None),
                ("firefox-container-6", "R-18", Some("R-18")),
                ("firefox-container-7", "Work: Alt", None),
            ]
        );
    }

    #[test]
    fn chooses_container_aware_profile_and_exports_netscape_jar_on_drop() {
        let profiles = [profile(CookiesBrowser::Zen, "zen", true)];
        let read_multi = |_: &BrowserProfile, _: &[String]| {
            Ok(vec![
                cookie(".x.com", "auth_token", 100),
                container_cookie(".x.com", "auth_token", 250, 6),
            ])
        };
        // Automatic picks the fresher container 6
        assert_eq!(
            choose_profile_and_container(
                &profiles,
                None,
                None,
                &HashMap::new(),
                "https://x.com/i/history/likes",
                read_multi
            )
            .map(|(p, ctx)| (p.name.as_str(), ctx)),
            Some(("zen", Some(6)))
        );
        // Per-site override picks explicit default
        let site_map = HashMap::from([("twitter".to_owned(), "firefox-default".to_owned())]);
        assert_eq!(
            choose_profile_and_container(
                &profiles,
                None,
                None,
                &site_map,
                "https://x.com/i/history/likes",
                read_multi
            )
            .map(|(p, ctx)| (p.name.as_str(), ctx)),
            Some(("zen", None))
        );
        // Explicit per-item override beats per-site override
        assert_eq!(
            choose_profile_and_container(
                &profiles,
                None,
                Some("firefox-container-6"),
                &site_map,
                "https://x.com/i/history/likes",
                read_multi
            )
            .map(|(p, ctx)| (p.name.as_str(), ctx)),
            Some(("zen", Some(6)))
        );

        let folder = tempfile::tempdir().unwrap();
        let db = folder.path().join("cookies.sqlite");
        Connection::open(&db)
            .unwrap()
            .execute_batch(
                "CREATE TABLE moz_cookies (host TEXT, isSecure INTEGER, path TEXT, expiry INTEGER, name TEXT, value TEXT, originAttributes TEXT);
                 INSERT INTO moz_cookies VALUES ('.x.com', 1, '/', 2000, 'auth_token', 'main_tok', '');
                 INSERT INTO moz_cookies VALUES ('.x.com', 1, '/', 2000, 'auth_token', 'alt_tok', '^userContextId=1');
                 INSERT INTO moz_cookies VALUES ('.x.com', 1, '/', 500, 'expired', 'old', '^userContextId=1');",
            )
            .unwrap();
        let jar_path = {
            let jar = export_firefox_netscape_cookies_from_db(&db, Some(1), 1000).unwrap();
            let text = fs::read_to_string(&jar.path).unwrap();
            assert!(text.contains("alt_tok"));
            assert!(!text.contains("main_tok"));
            assert!(!text.contains("expired"));
            jar.path.clone()
        };
        assert!(!jar_path.exists(), "temp cookie jar must delete on Drop");
    }

    #[test]
    fn filters_partitioned_cookies_isolates_default_and_matches_site_containers() {
        let folder = tempfile::tempdir().unwrap();
        let db = folder.path().join("cookies.sqlite");
        Connection::open(&db)
            .unwrap()
            .execute_batch(
                "CREATE TABLE moz_cookies (host TEXT, isSecure INTEGER, path TEXT, expiry INTEGER, lastAccessed INTEGER, name TEXT, value TEXT, originAttributes TEXT);
                 INSERT INTO moz_cookies VALUES ('.x.com', 1, '/', 2000, 100000000, 'auth_token', 'first_party', '^userContextId=1');
                 INSERT INTO moz_cookies VALUES ('.x.com', 1, '/', 2000, 999000000, 'auth_token', 'partitioned_tok', '^userContextId=1&partitionKey=%28https%2Cexample.com%29');",
            )
            .unwrap();
        let jar = export_firefox_netscape_cookies_from_db(&db, Some(1), 1000).unwrap();
        let text = fs::read_to_string(&jar.path).unwrap();
        assert!(text.contains("first_party"));
        assert!(!text.contains("partitioned_tok"));

        let normalized = normalize_site_cookie_sources(HashMap::from([
            (
                "https://www.X.com/i/history/likes".to_owned(),
                CookieSource::from_container(Some("firefox-container-6")).unwrap(),
            ),
            (
                "bsky.app".to_owned(),
                CookieSource::from_container(Some("firefox-container-2")).unwrap(),
            ),
            (
                "bad.site".to_owned(),
                CookieSource::from_parts(None, None, Some("not-a-store-id")).unwrap_or_default(),
            ),
        ]));
        assert_eq!(
            site_cookie_source_for(&normalized, "https://twitter.com/Someone/status/1")
                .and_then(|s| s.container)
                .as_deref(),
            Some("firefox-container-6")
        );
        assert_eq!(
            site_cookie_source_for(&normalized, "https://sub.bsky.app/profile/a")
                .and_then(|s| s.container)
                .as_deref(),
            Some("firefox-container-2")
        );
        assert_eq!(
            site_cookie_source_for(&normalized, "https://bad.site/post"),
            None
        );

        let profile_dir = folder.path().join("zen-profile");
        fs::create_dir_all(&profile_dir).unwrap();
        fs::write(
            profile_dir.join("containers.json"),
            r#"{"identities":[{"userContextId":6,"public":true,"name":"R-18"}]}"#,
        )
        .unwrap();
        let prof = BrowserProfile {
            browser: CookiesBrowser::Zen,
            name: "Default".to_owned(),
            path: profile_dir,
            default: true,
        };
        assert_eq!(
            cookie_auth_for(&prof, None, false),
            Some(CookieAuth::from_browser(format!(
                "{}::none",
                prof.cookies_arg()
            )))
        );
    }

    #[test]
    fn discovers_zen_custom_containers_across_profiles_and_synthesizes_from_cookies_db() {
        let folder = tempfile::tempdir().unwrap();
        let ff_dir = folder.path().join("ff.default");
        let zen_main = folder.path().join("zen.default");
        let zen_work = folder.path().join("zen.work");
        let chrome_dir = folder.path().join("Profile 1");
        fs::create_dir_all(&ff_dir).unwrap();
        fs::create_dir_all(&zen_main).unwrap();
        fs::create_dir_all(&zen_work).unwrap();
        fs::create_dir_all(chrome_dir.join("Network")).unwrap();

        // Firefox also uses context id 6 ("Shopping"); Zen Work must still keep its own R-18!
        write(
            &ff_dir.join("containers.json"),
            r#"{"identities":[{"userContextId":6,"public":true,"name":"Shopping"}]}"#,
        );
        // Zen omits `"public"` on custom container R-18 and has DB-only userContextId 9.
        write(
            &zen_main.join("containers.json"),
            r#"{"identities":[
                {"userContextId":1,"public":true,"icon":"fingerprint","color":"blue"},
                {"userContextId":5,"public":false,"name":"userContextIdInternal.thumbnail"}
            ]}"#,
        );
        Connection::open(zen_main.join("cookies.sqlite"))
            .unwrap()
            .execute_batch(
                "CREATE TABLE moz_cookies (host TEXT, name TEXT, value TEXT, expiry INTEGER, isSecure INTEGER, lastAccessed INTEGER, originAttributes TEXT);
                 INSERT INTO moz_cookies VALUES ('.x.com', 'auth_token', 'tok9', 0, 1, 1000, '^userContextId=9');
                 INSERT INTO moz_cookies VALUES ('.x.com', 'auth_token', 'tok_priv', 0, 1, 1000, '^userContextId=5');",
            )
            .unwrap();
        write(
            &zen_work.join("containers.json"),
            r#"{"identities":[{"userContextId":6,"color":"pink","name":"R-18"}]}"#,
        );

        let profiles = vec![
            BrowserProfile {
                browser: CookiesBrowser::Firefox,
                name: "Default".to_owned(),
                path: ff_dir,
                default: true,
            },
            BrowserProfile {
                browser: CookiesBrowser::Zen,
                name: "Default".to_owned(),
                path: zen_main,
                default: true,
            },
            BrowserProfile {
                browser: CookiesBrowser::Zen,
                name: "Work".to_owned(),
                path: zen_work,
                default: false,
            },
            BrowserProfile {
                browser: CookiesBrowser::Chrome,
                name: "Work Chrome".to_owned(),
                path: chrome_dir,
                default: true,
            },
        ];

        let discovered = available_cookie_sources_in(&profiles);
        assert!(discovered.iter().any(|entry| {
            entry.source.browser == Some(CookiesBrowser::Zen)
                && entry.source.profile.as_deref() == Some("zen.work")
                && entry.source.container.as_deref() == Some("firefox-container-6")
                && entry.container_name.as_deref() == Some("R-18")
                && entry.container_color.as_deref() == Some("pink")
        }));
        assert!(discovered.iter().any(|entry| {
            entry.source.browser == Some(CookiesBrowser::Zen)
                && entry.source.profile.as_deref() == Some("zen.default")
                && entry.source.container.as_deref() == Some("firefox-container-9")
                && entry.container_name.as_deref() == Some("Container 9")
        }));
        assert!(
            !discovered
                .iter()
                .any(|entry| { entry.source.container.as_deref() == Some("firefox-container-5") })
        );
        assert!(discovered.iter().any(|entry| {
            entry.source.browser == Some(CookiesBrowser::Chrome)
                && entry.source.profile.as_deref() == Some("Profile 1")
                && entry.source.container.is_none()
        }));
    }

    #[test]
    fn enforces_four_tier_cookie_precedence_and_explicit_chromium_profile() {
        let folder = tempfile::tempdir().unwrap();
        let zen_main_dir = folder.path().join("zen-main");
        let zen_work_dir = folder.path().join("zen-work");
        let chrome_dir = folder.path().join("Profile 1");
        fs::create_dir_all(&zen_main_dir).unwrap();
        fs::create_dir_all(&zen_work_dir).unwrap();
        fs::create_dir_all(&chrome_dir).unwrap();
        write(
            &zen_work_dir.join("containers.json"),
            r#"{"identities":[{"userContextId":6,"public":true,"color":"pink","name":"R-18"}]}"#,
        );
        let profiles = vec![
            BrowserProfile {
                browser: CookiesBrowser::Zen,
                name: "Default".to_owned(),
                path: zen_main_dir,
                default: true,
            },
            BrowserProfile {
                browser: CookiesBrowser::Zen,
                name: "Work".to_owned(),
                path: zen_work_dir,
                default: false,
            },
            BrowserProfile {
                browser: CookiesBrowser::Chrome,
                name: "Personal".to_owned(),
                path: chrome_dir.clone(),
                default: false,
            },
        ];
        // Automatic has freshest cookie in Zen Default container 1, Chrome is locked (Err).
        let read = |prof: &BrowserProfile, _: &[String]| -> io::Result<Vec<CookieUse>> {
            match prof.id().as_str() {
                "zen-main" => Ok(vec![container_cookie(".x.com", "auth_token", 500, 1)]),
                "zen-work" => Ok(vec![container_cookie(".x.com", "auth_token", 200, 6)]),
                _ => Err(io::Error::other("locked by browser")),
            }
        };

        let link = "https://x.com/i/history/likes";
        let chrome_src =
            CookieSource::from_parts(Some(CookiesBrowser::Chrome), Some("Profile 1"), None);
        let zen_work_r18 = CookieSource::from_parts(
            Some(CookiesBrowser::Zen),
            Some("zen-work"),
            Some("firefox-container-6"),
        );
        let zen_main_c1 = CookieSource::from_parts(
            Some(CookiesBrowser::Zen),
            Some("zen-main"),
            Some("firefox-container-1"),
        );
        let site_sources = HashMap::from([("x.com".to_owned(), zen_main_c1.clone().unwrap())]);

        // 1. Automatic picks freshest (zen-main, ctx 1) when no overrides exist
        let auto = resolve_cookies_in(
            &profiles,
            &CookieLookup {
                global_choice: Some(CookiesBrowser::Automatic),
                site_sources: &HashMap::new(),
                rule_source: None,
                explicit_source: None,
            },
            link,
            read,
        )
        .unwrap();
        assert_eq!(
            auto.attribution.unwrap().source.profile.as_deref(),
            Some("zen-main")
        );

        // 2. Site default overrides Automatic
        let site_resolved = resolve_cookies_in(
            &profiles,
            &CookieLookup {
                global_choice: Some(CookiesBrowser::Automatic),
                site_sources: &site_sources,
                rule_source: None,
                explicit_source: None,
            },
            link,
            read,
        )
        .unwrap();
        assert_eq!(
            site_resolved.attribution.unwrap().source,
            zen_main_c1.clone().unwrap()
        );

        // 3. Rule overrides Site default (to Zen Work R-18 with container attribution)
        let rule_resolved = resolve_cookies_in(
            &profiles,
            &CookieLookup {
                global_choice: Some(CookiesBrowser::Automatic),
                site_sources: &site_sources,
                rule_source: zen_work_r18.as_ref(),
                explicit_source: None,
            },
            link,
            read,
        )
        .unwrap();
        let attr = rule_resolved.attribution.unwrap();
        assert_eq!(attr.source, zen_work_r18.clone().unwrap());
        assert_eq!(attr.container_name.as_deref(), Some("R-18"));
        assert_eq!(attr.container_color.as_deref(), Some("pink"));

        // 4. Explicit Chrome Profile 1 overrides Rule even when Chrome DB is locked (read returns Err)
        let explicit_resolved = resolve_cookies_in(
            &profiles,
            &CookieLookup {
                global_choice: Some(CookiesBrowser::Automatic),
                site_sources: &site_sources,
                rule_source: zen_work_r18.as_ref(),
                explicit_source: chrome_src.as_ref(),
            },
            link,
            read,
        )
        .unwrap();
        assert_eq!(
            explicit_resolved.auth,
            CookieAuth::from_browser(format!("chrome:{}", chrome_dir.display()))
        );
        assert_eq!(
            explicit_resolved.attribution.unwrap().source,
            chrome_src.unwrap()
        );
    }

    #[cfg(windows)]
    #[test]
    fn built_in_site_sign_in_precedence_and_explicit_override() {
        let temp = tempfile::tempdir().unwrap();
        let store = site_accounts::SiteAccountStore::open(temp.path());
        let first = store
            .save(
                None,
                "x.com",
                "Work X",
                site_accounts::SiteSignInKind::BuiltIn,
                vec![site_accounts::SiteCookie {
                    domain: ".x.com".to_owned(),
                    include_subdomains: true,
                    path: "/".to_owned(),
                    secure: true,
                    expires: 0,
                    name: "auth_token".to_owned(),
                    value: "work_tok".to_owned(),
                    http_only: true,
                }],
                1_700_000_000_000,
            )
            .unwrap();
        let second = store
            .save(
                None,
                "x.com",
                "Alt X",
                site_accounts::SiteSignInKind::Imported,
                vec![site_accounts::SiteCookie {
                    domain: ".x.com".to_owned(),
                    include_subdomains: true,
                    path: "/".to_owned(),
                    secure: true,
                    expires: 0,
                    name: "auth_token".to_owned(),
                    value: "alt_tok".to_owned(),
                    http_only: true,
                }],
                1_700_000_100_000,
            )
            .unwrap();

        let zen_dir = temp.path().join("zen-main");
        fs::create_dir_all(&zen_dir).unwrap();
        let profiles = vec![BrowserProfile {
            browser: CookiesBrowser::Zen,
            name: "Main".to_owned(),
            path: zen_dir,
            default: true,
        }];
        let read = |_: &BrowserProfile, _: &[String]| -> io::Result<Vec<CookieUse>> {
            Ok(vec![CookieUse {
                host: ".x.com".to_owned(),
                name: "auth_token".to_owned(),
                last_used: 999,
                context_id: None,
            }])
        };
        let link = "https://x.com/someone/status/1";

        // 1. Built-in site sign-in beats Automatic browser detection and works even when global browser cookies = None.
        let resolved_auto = resolve_cookies_with(
            &profiles,
            &CookieLookup {
                global_choice: None,
                site_sources: &HashMap::new(),
                rule_source: None,
                explicit_source: None,
            },
            link,
            read,
            |id| store.export_temp_jar_by_id(id, 1_700_000_000),
            |l| store.export_temp_jar_for_link(l, 1_700_000_000),
        )
        .unwrap();
        assert_eq!(
            resolved_auto.attribution.as_ref().unwrap().source.browser,
            Some(CookiesBrowser::Tsundoku)
        );
        assert_eq!(
            resolved_auto
                .attribution
                .as_ref()
                .unwrap()
                .source
                .profile
                .as_deref(),
            Some(second.id.as_str())
        );

        // 2. Explicit browser override beats Built-In site sign-in.
        let zen_override =
            CookieSource::from_parts(Some(CookiesBrowser::Zen), Some("zen-main"), None);
        let resolved_override = resolve_cookies_with(
            &profiles,
            &CookieLookup {
                global_choice: Some(CookiesBrowser::Automatic),
                site_sources: &HashMap::new(),
                rule_source: None,
                explicit_source: zen_override.as_ref(),
            },
            link,
            read,
            |id| store.export_temp_jar_by_id(id, 1_700_000_000),
            |l| store.export_temp_jar_for_link(l, 1_700_000_000),
        )
        .unwrap();
        assert_eq!(
            resolved_override
                .attribution
                .as_ref()
                .unwrap()
                .source
                .browser,
            Some(CookiesBrowser::Zen)
        );

        // 3. Explicit CookiesBrowser::Tsundoku override selects the pinned built-in account (`first`).
        let pinned =
            CookieSource::from_parts(Some(CookiesBrowser::Tsundoku), Some(&first.id), None);
        let resolved_pinned = resolve_cookies_with(
            &profiles,
            &CookieLookup {
                global_choice: Some(CookiesBrowser::Automatic),
                site_sources: &HashMap::new(),
                rule_source: None,
                explicit_source: pinned.as_ref(),
            },
            link,
            read,
            |id| store.export_temp_jar_by_id(id, 1_700_000_000),
            |l| store.export_temp_jar_for_link(l, 1_700_000_000),
        )
        .unwrap();
        assert_eq!(
            resolved_pinned
                .attribution
                .as_ref()
                .unwrap()
                .source
                .profile
                .as_deref(),
            Some(first.id.as_str())
        );

        // 4. Sign-in state sees SignedIn when built-in site sign-in exists.
        assert_eq!(
            sign_in_state_with(
                &profiles,
                &CookieLookup {
                    global_choice: None,
                    site_sources: &HashMap::new(),
                    rule_source: None,
                    explicit_source: None,
                },
                link,
                read,
                |id| store.has_id(id),
                |l| store.has_for_link(l),
            ),
            SignInCookies::SignedIn
        );
    }
}
