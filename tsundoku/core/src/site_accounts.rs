//! Multi-site built-in sign-ins (`Settings → Accounts → Sign-Ins`): cookies captured from Tsundoku's isolated
//! WebView2 sign-in windows (including `HttpOnly` cookies) or imported from a standard Netscape `cookies.txt` file.
//!
//! Cookie values live only in DPAPI-encrypted JSON files under `accounts/sites/<id>.json`, never in `settings.json`,
//! backups, debug logs, or frontend IPC payloads. When a download or preview resolves to a built-in site sign-in,
//! an ephemeral Netscape jar is written inside `accounts/site-cookies-tmp/` via `TempCookieFile` and deleted on drop.

use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, PoisonError, RwLock};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::atomic_file::write_atomically;
use crate::browsers::TempCookieFile;
use crate::protected::{protect, unprotect};
use crate::sites;

const SITES_DIR: &str = "sites";
const TEMP_JARS_DIR: &str = "site-cookies-tmp";
const MAX_IMPORT_BYTES: u64 = 8 * 1024 * 1024;
const HTTP_ONLY_PREFIX: &str = "#HttpOnly_";

static NEXT_JAR: AtomicU64 = AtomicU64::new(0);
static STORE: OnceLock<SiteAccountStore> = OnceLock::new();

/// One HTTP cookie stored encrypted on disk and serialized to ephemeral Netscape jars at run time.
/// Custom `Debug` always redacts `value`. Never exported to TypeScript.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteCookie {
    pub domain: String,
    pub include_subdomains: bool,
    pub path: String,
    pub secure: bool,
    pub expires: i64,
    pub name: String,
    pub value: String,
    pub http_only: bool,
}

impl fmt::Debug for SiteCookie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SiteCookie")
            .field("domain", &self.domain)
            .field("include_subdomains", &self.include_subdomains)
            .field("path", &self.path)
            .field("secure", &self.secure)
            .field("expires", &self.expires)
            .field("name", &self.name)
            .field("value", &"[REDACTED]")
            .field("http_only", &self.http_only)
            .finish()
    }
}

/// How a built-in site sign-in's cookies were obtained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SiteSignInKind {
    BuiltIn,
    Imported,
}

/// Public summary of a saved multi-site sign-in shown in Settings and Cookie Source pickers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SiteSignIn {
    pub id: String,
    pub site: String,
    pub label: String,
    pub kind: SiteSignInKind,
    pub cookie_count: u32,
    pub domains: Vec<String>,
    #[ts(type = "number")]
    pub updated_at: i64,
}

/// Why saving, importing, renaming, or removing a built-in site sign-in failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum SiteSignInError {
    #[error("Enter a valid site domain or URL.")]
    InvalidSite,
    #[error("No valid non-expired cookies were found to save.")]
    NoCookies,
    #[error("Couldn't read cookie file: {detail}")]
    InvalidCookieFile { detail: String },
    #[error("That saved sign-in could not be found.")]
    NotFound,
    #[error("Couldn't store the sign-in: {detail}")]
    Storage { detail: String },
}

/// Live WebView2 sign-in session metadata surfaced to Settings and Needs an Account prompts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SiteSignInSessionState {
    pub session_id: String,
    pub site: String,
    pub label: String,
    pub url: String,
    pub window_open: bool,
    pub captured_count: u32,
    pub existing_id: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeptSiteSignIn {
    id: String,
    site: String,
    label: String,
    kind: SiteSignInKind,
    #[serde(default)]
    domains: Vec<String>,
    updated_at: i64,
    /// DPAPI-encrypted UTF-8 JSON of `Vec<SiteCookie>`, base64-encoded.
    cookies: String,
}

#[derive(Clone)]
struct LoadedEntry {
    meta: SiteSignIn,
    cookies: Vec<SiteCookie>,
}

/// Thread-safe DPAPI-backed store of multi-site sign-in sessions.
pub struct SiteAccountStore {
    folder: PathBuf,
    entries: RwLock<HashMap<String, LoadedEntry>>,
}

impl SiteAccountStore {
    /// Opens `accounts_folder`, decrypting any saved `sites/*.json` entries (skipping damaged/foreign-user files).
    pub fn open(accounts_folder: &Path) -> Self {
        let mut entries = HashMap::new();
        let sites_dir = accounts_folder.join(SITES_DIR);
        if let Ok(read_dir) = fs::read_dir(&sites_dir) {
            for item in read_dir.flatten() {
                let path = item.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                    continue;
                }
                if let Some(loaded) = read_entry(&path) {
                    entries.insert(loaded.meta.id.clone(), loaded);
                }
            }
        }
        Self {
            folder: accounts_folder.to_path_buf(),
            entries: RwLock::new(entries),
        }
    }

    /// Removes orphaned ephemeral Netscape cookie jars left behind by an unexpected exit.
    pub fn remove_left_jars(accounts_folder: &Path) {
        let dir = accounts_folder.join(TEMP_JARS_DIR);
        let Ok(read_dir) = fs::read_dir(&dir) else {
            return;
        };
        for item in read_dir.flatten() {
            let path = item.path();
            if path.is_file() {
                let _ = fs::remove_file(path);
            }
        }
    }

    /// Lists all saved built-in site sign-ins ordered by site, label, and ID.
    pub fn list(&self) -> Vec<SiteSignIn> {
        let guard = self.entries.read().unwrap_or_else(PoisonError::into_inner);
        let mut items: Vec<SiteSignIn> = guard.values().map(|entry| entry.meta.clone()).collect();
        sort_sign_ins(&mut items);
        items
    }

    /// Returns whether `id` exists in the store.
    pub fn has_id(&self, id: &str) -> bool {
        self.entries
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .contains_key(id)
    }

    /// Encrypts and stores cookies for a site (preserving `id` when refreshing/replacing `existing_id`).
    pub fn save(
        &self,
        existing_id: Option<&str>,
        raw_site: &str,
        raw_label: &str,
        kind: SiteSignInKind,
        cookies: Vec<SiteCookie>,
        now_ms: i64,
    ) -> Result<SiteSignIn, SiteSignInError> {
        let now_secs = now_ms.div_euclid(1000);
        let filtered: Vec<SiteCookie> = cookies
            .into_iter()
            .filter(|cookie| is_valid_cookie(cookie, now_secs))
            .collect();
        if filtered.is_empty() {
            return Err(SiteSignInError::NoCookies);
        }

        let site = normalize_site_domain(raw_site)
            .or_else(|| infer_site_from_cookies(&filtered))
            .ok_or(SiteSignInError::InvalidSite)?;
        let domains = extract_domains(&site, &filtered);
        let trimmed_label = raw_label.trim();

        let mut guard = self.entries.write().unwrap_or_else(PoisonError::into_inner);
        let existing_label = existing_id
            .and_then(|id| guard.get(id))
            .map(|entry| entry.meta.label.clone());
        let id = match existing_id.map(str::trim).filter(|id| !id.is_empty()) {
            Some(wanted) if guard.contains_key(wanted) => wanted.to_owned(),
            _ => allocate_id(&site, &guard),
        };
        let label = if !trimmed_label.is_empty() {
            trimmed_label.to_owned()
        } else {
            existing_label.unwrap_or_else(|| site.clone())
        };

        let meta = SiteSignIn {
            id: id.clone(),
            site,
            label,
            kind,
            cookie_count: u32::try_from(filtered.len()).unwrap_or(u32::MAX),
            domains,
            updated_at: now_ms,
        };
        write_entry(&self.folder.join(SITES_DIR), &meta, &filtered)?;
        guard.insert(
            id,
            LoadedEntry {
                meta: meta.clone(),
                cookies: filtered,
            },
        );
        Ok(meta)
    }

    /// Parses and imports a Netscape `cookies.txt` file at `path`.
    pub fn import_file(
        &self,
        path: &Path,
        existing_id: Option<&str>,
        raw_site: &str,
        raw_label: &str,
        now_ms: i64,
    ) -> Result<SiteSignIn, SiteSignInError> {
        let metadata = fs::metadata(path).map_err(|error| SiteSignInError::InvalidCookieFile {
            detail: error.to_string(),
        })?;
        if metadata.len() > MAX_IMPORT_BYTES {
            return Err(SiteSignInError::InvalidCookieFile {
                detail: "File exceeds the 8 MB limit.".to_owned(),
            });
        }
        let text =
            fs::read_to_string(path).map_err(|error| SiteSignInError::InvalidCookieFile {
                detail: error.to_string(),
            })?;
        let cookies = parse_netscape_cookies(&text, now_ms.div_euclid(1000))?;
        self.save(
            existing_id,
            raw_site,
            raw_label,
            SiteSignInKind::Imported,
            cookies,
            now_ms,
        )
    }

    /// Updates a saved sign-in's recognizable label.
    pub fn rename(&self, id: &str, raw_label: &str) -> Result<SiteSignIn, SiteSignInError> {
        let trimmed = raw_label.trim();
        let mut guard = self.entries.write().unwrap_or_else(PoisonError::into_inner);
        let existing = guard.get(id).ok_or(SiteSignInError::NotFound)?.clone();
        let next_label = if trimmed.is_empty() {
            existing.meta.site.clone()
        } else {
            trimmed.to_owned()
        };
        let mut next_meta = existing.meta.clone();
        next_meta.label = next_label;
        write_entry(&self.folder.join(SITES_DIR), &next_meta, &existing.cookies)?;
        guard.insert(
            id.to_owned(),
            LoadedEntry {
                meta: next_meta.clone(),
                cookies: existing.cookies,
            },
        );
        Ok(next_meta)
    }

    /// Deletes a saved sign-in from memory and disk.
    pub fn remove(&self, id: &str) -> Result<bool, SiteSignInError> {
        let mut guard = self.entries.write().unwrap_or_else(PoisonError::into_inner);
        let existed = guard.remove(id).is_some();
        let path = entry_path(&self.folder.join(SITES_DIR), id);
        if let Err(error) = fs::remove_file(path)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            return Err(SiteSignInError::Storage {
                detail: error.to_string(),
            });
        }
        Ok(existed)
    }

    /// Finds the best saved sign-in matching `link` (longest matching domain, then newest `updated_at`).
    pub fn match_for_link(&self, link: &str) -> Option<SiteSignIn> {
        let host = sites::host(link)?;
        let alias_domains: Vec<&str> = sites::sign_in_site(link)
            .map(|known| known.domains.to_vec())
            .unwrap_or_default();
        let guard = self.entries.read().unwrap_or_else(PoisonError::into_inner);
        pick_best_entry(guard.values(), &host, &alias_domains).map(|(_, entry)| entry.meta.clone())
    }

    /// Returns whether any saved sign-in covers `link`.
    pub fn has_for_link(&self, link: &str) -> bool {
        self.match_for_link(link).is_some()
    }

    /// Lists saved sign-ins whose primary site or captured domains match any of `domains`.
    pub fn matching_sign_ins_for_domains(&self, domains: &[&str]) -> Vec<SiteSignIn> {
        let guard = self.entries.read().unwrap_or_else(PoisonError::into_inner);
        let mut matched: Vec<SiteSignIn> = guard
            .values()
            .filter(|entry| {
                domains.iter().any(|wanted| {
                    sites::on_domain(&entry.meta.site, wanted)
                        || entry
                            .meta
                            .domains
                            .iter()
                            .any(|domain| sites::on_domain(domain, wanted))
                })
            })
            .map(|entry| entry.meta.clone())
            .collect();
        sort_sign_ins(&mut matched);
        matched
    }

    /// Exports an ephemeral Netscape cookie file for explicit sign-in `id`.
    pub fn export_temp_jar_by_id(
        &self,
        id: &str,
        now_secs: i64,
    ) -> Option<(Arc<TempCookieFile>, SiteSignIn)> {
        let guard = self.entries.read().unwrap_or_else(PoisonError::into_inner);
        let entry = guard.get(id)?.clone();
        drop(guard);
        let jar = write_temp_jar(&self.folder, &entry.cookies, now_secs)?;
        Some((jar, entry.meta))
    }

    /// Resolves the best matching saved sign-in for `link` and exports an ephemeral Netscape cookie file for it.
    pub fn export_temp_jar_for_link(
        &self,
        link: &str,
        now_secs: i64,
    ) -> Option<(Arc<TempCookieFile>, SiteSignIn)> {
        let host = sites::host(link)?;
        let alias_domains: Vec<&str> = sites::sign_in_site(link)
            .map(|known| known.domains.to_vec())
            .unwrap_or_default();
        let guard = self.entries.read().unwrap_or_else(PoisonError::into_inner);
        let (_, entry) = pick_best_entry(guard.values(), &host, &alias_domains)?;
        let entry = entry.clone();
        drop(guard);
        let jar = write_temp_jar(&self.folder, &entry.cookies, now_secs)?;
        Some((jar, entry.meta))
    }
}

/// Opens the process-wide site sign-in store from `accounts_folder`, removing leftover temp jars first.
pub fn open(accounts_folder: &Path) {
    SiteAccountStore::remove_left_jars(accounts_folder);
    let _ = STORE.set(SiteAccountStore::open(accounts_folder));
}

pub fn remove_left_jars(accounts_folder: &Path) {
    SiteAccountStore::remove_left_jars(accounts_folder);
}

pub fn list() -> Vec<SiteSignIn> {
    STORE.get().map_or_else(Vec::new, SiteAccountStore::list)
}

pub fn has_id(id: &str) -> bool {
    STORE.get().is_some_and(|store| store.has_id(id))
}

pub fn has_for_link(link: &str) -> bool {
    STORE.get().is_some_and(|store| store.has_for_link(link))
}

pub fn matching_sign_ins_for_domains(domains: &[&str]) -> Vec<SiteSignIn> {
    STORE.get().map_or_else(Vec::new, |store| {
        store.matching_sign_ins_for_domains(domains)
    })
}

pub fn save(
    existing_id: Option<&str>,
    raw_site: &str,
    raw_label: &str,
    kind: SiteSignInKind,
    cookies: Vec<SiteCookie>,
    now_ms: i64,
) -> Result<SiteSignIn, SiteSignInError> {
    let store = STORE.get().ok_or_else(|| SiteSignInError::Storage {
        detail: "The accounts folder isn't ready yet.".to_owned(),
    })?;
    store.save(existing_id, raw_site, raw_label, kind, cookies, now_ms)
}

pub fn import_file(
    path: &Path,
    existing_id: Option<&str>,
    raw_site: &str,
    raw_label: &str,
    now_ms: i64,
) -> Result<SiteSignIn, SiteSignInError> {
    let store = STORE.get().ok_or_else(|| SiteSignInError::Storage {
        detail: "The accounts folder isn't ready yet.".to_owned(),
    })?;
    store.import_file(path, existing_id, raw_site, raw_label, now_ms)
}

pub fn rename(id: &str, label: &str) -> Result<SiteSignIn, SiteSignInError> {
    let store = STORE.get().ok_or_else(|| SiteSignInError::Storage {
        detail: "The accounts folder isn't ready yet.".to_owned(),
    })?;
    store.rename(id, label)
}

pub fn remove(id: &str) -> Result<bool, SiteSignInError> {
    let store = STORE.get().ok_or_else(|| SiteSignInError::Storage {
        detail: "The accounts folder isn't ready yet.".to_owned(),
    })?;
    store.remove(id)
}

pub fn export_temp_jar_by_id(id: &str, now_secs: i64) -> Option<(Arc<TempCookieFile>, SiteSignIn)> {
    STORE.get()?.export_temp_jar_by_id(id, now_secs)
}

pub fn export_temp_jar_for_link(
    link: &str,
    now_secs: i64,
) -> Option<(Arc<TempCookieFile>, SiteSignIn)> {
    STORE.get()?.export_temp_jar_for_link(link, now_secs)
}

/// Normalizes a typed domain or URL (`"https://www.ExHentai.org/g/1"` -> `"exhentai.org"`).
pub fn normalize_site_domain(raw: &str) -> Option<String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return None;
    }
    let without_scheme = trimmed
        .split_once("://")
        .map_or(trimmed.as_str(), |(_, rest)| rest);
    let authority = without_scheme.split(['/', '?', '#']).next()?;
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = host.split(':').next()?;
    let host = host.strip_prefix("www.").unwrap_or(host).trim_matches('.');
    if host.is_empty()
        || !host.contains('.')
        || host
            .bytes()
            .any(|b| !(b.is_ascii_alphanumeric() || b == b'.' || b == b'-'))
    {
        return None;
    }
    Some(host.to_owned())
}

/// Parses a Netscape `cookies.txt` text into non-expired cookies (supporting `#HttpOnly_` prefixes).
pub fn parse_netscape_cookies(
    text: &str,
    now_secs: i64,
) -> Result<Vec<SiteCookie>, SiteSignInError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut cookies = Vec::new();
    let mut non_comment_lines = 0usize;
    let mut valid_syntax_lines = 0usize;

    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (http_only, body) = if let Some(rest) = trimmed.strip_prefix(HTTP_ONLY_PREFIX) {
            (true, rest)
        } else if trimmed.starts_with('#') {
            continue;
        } else {
            (false, line)
        };

        non_comment_lines += 1;
        let parts: Vec<&str> = body.splitn(7, '\t').collect();
        if parts.len() != 7 {
            continue;
        }
        let Some(include_subdomains) = parse_bool(parts[1]) else {
            continue;
        };
        let Some(secure) = parse_bool(parts[3]) else {
            continue;
        };
        let Ok(expires) = parts[4].trim().parse::<i64>() else {
            continue;
        };

        let raw_domain = parts[0].trim();
        let path = parts[2].trim();
        let name = parts[5].trim();
        let value = parts[6];
        if raw_domain.is_empty() || name.is_empty() {
            continue;
        }
        if has_control_chars(raw_domain)
            || has_control_chars(path)
            || has_control_chars(name)
            || value.contains(['\r', '\n', '\t', '\0'])
        {
            continue;
        }
        valid_syntax_lines += 1;
        if expires > 0 && expires <= now_secs {
            continue;
        }

        let normalized_domain = if include_subdomains && !raw_domain.starts_with('.') {
            format!(".{raw_domain}")
        } else {
            raw_domain.to_owned()
        };
        cookies.push(SiteCookie {
            domain: normalized_domain,
            include_subdomains,
            path: if path.is_empty() {
                "/".to_owned()
            } else {
                path.to_owned()
            },
            secure,
            expires: expires.max(0),
            name: name.to_owned(),
            value: value.to_owned(),
            http_only,
        });
    }

    if non_comment_lines == 0 {
        return Err(SiteSignInError::NoCookies);
    }
    if valid_syntax_lines == 0 {
        return Err(SiteSignInError::InvalidCookieFile {
            detail: "Expected Netscape cookies.txt tab-separated columns.".to_owned(),
        });
    }
    if cookies.is_empty() {
        return Err(SiteSignInError::NoCookies);
    }
    Ok(cookies)
}

/// Serializes cookies to standard 7-column Netscape `cookies.txt` format readable by both `yt-dlp` and `gallery-dl`.
/// Intentionally omits `#HttpOnly_` prefixes so Python `http.cookiejar.MozillaCookieJar` does not skip them.
pub fn format_netscape_cookies(cookies: &[SiteCookie], now_secs: i64) -> String {
    let mut out = String::from("# Netscape HTTP Cookie File\n");
    for cookie in cookies {
        if !is_valid_cookie(cookie, now_secs) {
            continue;
        }
        let domain = cookie.domain.trim();
        let include_subdomains = if cookie.include_subdomains || domain.starts_with('.') {
            "TRUE"
        } else {
            "FALSE"
        };
        let path = if cookie.path.is_empty() {
            "/"
        } else {
            cookie.path.as_str()
        };
        let secure = if cookie.secure { "TRUE" } else { "FALSE" };
        let expires = cookie.expires.max(0);
        out.push_str(&format!(
            "{domain}\t{include_subdomains}\t{path}\t{secure}\t{expires}\t{}\t{}\n",
            cookie.name, cookie.value
        ));
    }
    out
}

/// Infers the most likely primary site domain from a set of cookies.
pub fn infer_site_from_cookies(cookies: &[SiteCookie]) -> Option<String> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for cookie in cookies {
        if let Some(domain) = normalize_site_domain(&cookie.domain) {
            *counts.entry(domain).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .max_by(|(a_dom, a_count), (b_dom, b_count)| {
            a_count
                .cmp(b_count)
                .then_with(|| b_dom.len().cmp(&a_dom.len()))
        })
        .map(|(dom, _)| dom)
}

/// Collects unique normalized domains (`primary_site` first).
pub fn extract_domains(primary_site: &str, cookies: &[SiteCookie]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    if let Some(primary) = normalize_site_domain(primary_site)
        && seen.insert(primary.clone())
    {
        out.push(primary);
    }
    for cookie in cookies {
        if let Some(domain) = normalize_site_domain(&cookie.domain)
            && seen.insert(domain.clone())
        {
            out.push(domain);
        }
    }
    out
}

fn is_valid_cookie(cookie: &SiteCookie, now_secs: i64) -> bool {
    if cookie.domain.trim().is_empty() || cookie.name.trim().is_empty() {
        return false;
    }
    if cookie.expires > 0 && cookie.expires <= now_secs {
        return false;
    }
    !has_control_chars(&cookie.domain)
        && !has_control_chars(&cookie.path)
        && !has_control_chars(&cookie.name)
        && !cookie.value.contains(['\r', '\n', '\t', '\0'])
}

fn has_control_chars(value: &str) -> bool {
    value
        .chars()
        .any(|c| c.is_control() || c == '\t' || c == '\r' || c == '\n')
}

fn parse_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Some(true),
        "false" | "0" | "no" => Some(false),
        _ => None,
    }
}

fn sort_sign_ins(items: &mut [SiteSignIn]) {
    items.sort_by(|a, b| {
        a.site
            .cmp(&b.site)
            .then_with(|| {
                a.label
                    .to_ascii_lowercase()
                    .cmp(&b.label.to_ascii_lowercase())
            })
            .then_with(|| a.id.cmp(&b.id))
    });
}

fn pick_best_entry<'a>(
    entries: impl Iterator<Item = &'a LoadedEntry>,
    host: &str,
    alias_domains: &[&str],
) -> Option<(usize, &'a LoadedEntry)> {
    let mut best: Option<(usize, i64, &'a LoadedEntry)> = None;
    for entry in entries {
        let mut score = domain_match_score(host, &entry.meta);
        if score == 0 && !alias_domains.is_empty() {
            score = alias_match_score(alias_domains, &entry.meta);
        }
        if score == 0 {
            continue;
        }
        let replace = match best {
            None => true,
            Some((best_score, best_ts, _)) => {
                score > best_score || (score == best_score && entry.meta.updated_at > best_ts)
            }
        };
        if replace {
            best = Some((score, entry.meta.updated_at, entry));
        }
    }
    best.map(|(score, _, entry)| (score, entry))
}

fn domain_match_score(host: &str, meta: &SiteSignIn) -> usize {
    let mut best = 0usize;
    if sites::on_domain(host, &meta.site) {
        best = best.max(meta.site.len() + 1000);
    }
    for domain in &meta.domains {
        if sites::on_domain(host, domain) {
            best = best.max(domain.len());
        }
    }
    best
}

fn alias_match_score(alias_domains: &[&str], meta: &SiteSignIn) -> usize {
    for wanted in alias_domains {
        if sites::on_domain(&meta.site, wanted)
            || meta.domains.iter().any(|d| sites::on_domain(d, wanted))
        {
            return wanted.len();
        }
    }
    0
}

fn allocate_id(site: &str, existing: &HashMap<String, LoadedEntry>) -> String {
    let base: String = site
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let base = if base.is_empty() {
        "site".to_owned()
    } else {
        base
    };
    if !existing.contains_key(&base) {
        return base;
    }
    for suffix in 2..=9999 {
        let candidate = format!("{base}-{suffix}");
        if !existing.contains_key(&candidate) {
            return candidate;
        }
    }
    format!("{base}-{}", NEXT_JAR.fetch_add(1, Ordering::Relaxed))
}

fn entry_path(sites_dir: &Path, id: &str) -> PathBuf {
    sites_dir.join(format!("{id}.json"))
}

fn read_entry(path: &Path) -> Option<LoadedEntry> {
    let text = fs::read_to_string(path).ok()?;
    let kept: KeptSiteSignIn = serde_json::from_str(&text).ok()?;
    let sealed = STANDARD.decode(kept.cookies).ok()?;
    let raw = unprotect(&sealed).ok()?;
    let cookies: Vec<SiteCookie> = serde_json::from_slice(&raw).ok()?;
    let cookie_count = u32::try_from(cookies.len()).unwrap_or(u32::MAX);
    let domains = if kept.domains.is_empty() {
        extract_domains(&kept.site, &cookies)
    } else {
        kept.domains
    };
    Some(LoadedEntry {
        meta: SiteSignIn {
            id: kept.id,
            site: kept.site,
            label: kept.label,
            kind: kept.kind,
            cookie_count,
            domains,
            updated_at: kept.updated_at,
        },
        cookies,
    })
}

fn write_entry(
    sites_dir: &Path,
    meta: &SiteSignIn,
    cookies: &[SiteCookie],
) -> Result<(), SiteSignInError> {
    let payload = serde_json::to_vec(cookies).map_err(|error| SiteSignInError::Storage {
        detail: error.to_string(),
    })?;
    let sealed = protect(&payload).map_err(|detail| SiteSignInError::Storage { detail })?;
    let kept = KeptSiteSignIn {
        id: meta.id.clone(),
        site: meta.site.clone(),
        label: meta.label.clone(),
        kind: meta.kind,
        domains: meta.domains.clone(),
        updated_at: meta.updated_at,
        cookies: STANDARD.encode(sealed),
    };
    let encoded = serde_json::to_vec_pretty(&kept).map_err(|error| SiteSignInError::Storage {
        detail: error.to_string(),
    })?;
    write_atomically(&entry_path(sites_dir, &meta.id), &encoded).map_err(|error| {
        SiteSignInError::Storage {
            detail: error.to_string(),
        }
    })
}

/// A file of `cookies` for a tool to read, deleted once nothing uses it any more.
pub(crate) fn temp_jar(cookies: &[SiteCookie], now_secs: i64) -> Option<Arc<TempCookieFile>> {
    write_temp_jar(&STORE.get()?.folder, cookies, now_secs)
}

fn write_temp_jar(
    accounts_folder: &Path,
    cookies: &[SiteCookie],
    now_secs: i64,
) -> Option<Arc<TempCookieFile>> {
    let dir = accounts_folder.join(TEMP_JARS_DIR);
    fs::create_dir_all(&dir).ok()?;
    let contents = format_netscape_cookies(cookies, now_secs);
    let file_name = format!(
        "tsundoku-site-{}-{}.txt",
        std::process::id(),
        NEXT_JAR.fetch_add(1, Ordering::Relaxed)
    );
    let path = dir.join(file_name);
    fs::write(&path, contents).ok()?;
    Some(Arc::new(TempCookieFile { path }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_netscape_cookies_with_http_only_and_crlf() {
        let now = 1_700_000_000;
        let input = "\u{feff}# Netscape HTTP Cookie File\r\n\
                     # This is a comment\r\n\
                     \r\n\
                     #HttpOnly_.exhentai.org\tTRUE\t/\tTRUE\t1900000000\tigneous\tabc123\r\n\
                     .exhentai.org\tTRUE\t/\tFALSE\t0\tipb_member_id\t42\r\n\
                     exhentai.org\tFALSE\t/g\tTRUE\t1600000000\texpired_tok\told\r\n";

        let parsed = parse_netscape_cookies(input, now).unwrap();
        assert_eq!(parsed.len(), 2);
        assert!(parsed[0].http_only);
        assert_eq!(parsed[0].domain, ".exhentai.org");
        assert!(parsed[0].secure);
        assert_eq!(parsed[0].name, "igneous");
        assert_eq!(parsed[0].value, "abc123");
        assert!(!parsed[1].http_only);
        assert_eq!(parsed[1].expires, 0);
        assert_eq!(parsed[1].name, "ipb_member_id");
    }

    #[test]
    fn rejects_invalid_or_empty_cookie_files() {
        assert_eq!(
            parse_netscape_cookies("# header only\n\n", 100),
            Err(SiteSignInError::NoCookies)
        );
        assert!(matches!(
            parse_netscape_cookies("not-a-netscape-file", 100),
            Err(SiteSignInError::InvalidCookieFile { .. })
        ));
        let only_expired = "exhentai.org\tFALSE\t/\tTRUE\t50\told\tval\n";
        assert_eq!(
            parse_netscape_cookies(only_expired, 100),
            Err(SiteSignInError::NoCookies)
        );
    }

    #[test]
    fn formats_netscape_cookies_without_http_only_comment_prefix() {
        let cookies = vec![
            SiteCookie {
                domain: ".exhentai.org".to_owned(),
                include_subdomains: true,
                path: "/".to_owned(),
                secure: true,
                expires: 1_900_000_000,
                name: "igneous".to_owned(),
                value: "secret_token_xyz".to_owned(),
                http_only: true,
            },
            SiteCookie {
                domain: ".exhentai.org".to_owned(),
                include_subdomains: true,
                path: "/".to_owned(),
                secure: false,
                expires: 100,
                name: "stale".to_owned(),
                value: "gone".to_owned(),
                http_only: false,
            },
        ];
        let debug_text = format!("{:?}", cookies[0]);
        assert!(!debug_text.contains("secret_token_xyz"));
        assert!(debug_text.contains("[REDACTED]"));

        let serialized = format_netscape_cookies(&cookies, 1_700_000_000);
        assert!(serialized.starts_with("# Netscape HTTP Cookie File\n"));
        assert!(!serialized.contains("#HttpOnly_"));
        assert!(
            serialized
                .contains(".exhentai.org\tTRUE\t/\tTRUE\t1900000000\tigneous\tsecret_token_xyz\n")
        );
        assert!(!serialized.contains("stale"));
    }

    #[cfg(windows)]
    #[test]
    fn encrypts_on_disk_exports_ephemeral_jar_and_cleans_up_on_drop() {
        let temp = tempfile::tempdir().unwrap();
        let store = SiteAccountStore::open(temp.path());
        let saved = store
            .save(
                None,
                "https://www.ExHentai.org/g/123/abc/",
                "Main EH",
                SiteSignInKind::BuiltIn,
                vec![SiteCookie {
                    domain: ".exhentai.org".to_owned(),
                    include_subdomains: true,
                    path: "/".to_owned(),
                    secure: true,
                    expires: 0,
                    name: "igneous".to_owned(),
                    value: "super_secret_eh_cookie".to_owned(),
                    http_only: true,
                }],
                1_700_000_000_000,
            )
            .unwrap();
        assert_eq!(saved.id, "exhentai.org");
        assert_eq!(saved.site, "exhentai.org");
        assert_eq!(saved.label, "Main EH");
        assert_eq!(saved.cookie_count, 1);

        // On-disk JSON never holds plaintext cookie value.
        let on_disk =
            fs::read_to_string(temp.path().join("sites").join("exhentai.org.json")).unwrap();
        assert!(!on_disk.contains("super_secret_eh_cookie"));
        assert!(!on_disk.contains("igneous"));

        // Re-opening from disk decrypts and matches ExHentai links.
        let reopened = SiteAccountStore::open(temp.path());
        assert_eq!(reopened.list(), vec![saved.clone()]);
        assert!(reopened.has_for_link("https://exhentai.org/g/123/456/"));
        assert!(!reopened.has_for_link("https://example.org/"));

        // Refreshing preserves existing ID.
        let refreshed = reopened
            .save(
                Some(&saved.id),
                "exhentai.org",
                "",
                SiteSignInKind::BuiltIn,
                vec![SiteCookie {
                    domain: ".exhentai.org".to_owned(),
                    include_subdomains: true,
                    path: "/".to_owned(),
                    secure: true,
                    expires: 0,
                    name: "ipb_pass_hash".to_owned(),
                    value: "second_secret".to_owned(),
                    http_only: false,
                }],
                1_700_000_500_000,
            )
            .unwrap();
        assert_eq!(refreshed.id, saved.id);
        assert_eq!(refreshed.label, "Main EH");

        // Ephemeral jar contains plain cookie row and deletes itself on drop.
        let jar_path = {
            let (jar, matched) = reopened
                .export_temp_jar_for_link("https://exhentai.org/g/1/2/", 1_700_000_000)
                .unwrap();
            assert_eq!(matched.id, saved.id);
            let jar_contents = fs::read_to_string(&jar.path).unwrap();
            assert!(jar_contents.contains("ipb_pass_hash\tsecond_secret"));
            jar.path.clone()
        };
        assert!(!jar_path.exists());

        // Leftover temp jars get cleaned on startup.
        let leftover = temp.path().join(TEMP_JARS_DIR).join("stale.txt");
        fs::create_dir_all(leftover.parent().unwrap()).unwrap();
        fs::write(&leftover, "stale").unwrap();
        SiteAccountStore::remove_left_jars(temp.path());
        assert!(!leftover.exists());

        // Rename and remove work cleanly.
        let renamed = reopened.rename(&saved.id, "Alt EH").unwrap();
        assert_eq!(renamed.label, "Alt EH");
        assert!(reopened.remove(&saved.id).unwrap());
        assert!(reopened.list().is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn resolves_domain_aliases_such_as_twitter_for_x_and_subdomains() {
        let temp = tempfile::tempdir().unwrap();
        let store = SiteAccountStore::open(temp.path());
        store
            .save(
                None,
                "x.com",
                "Work X",
                SiteSignInKind::Imported,
                vec![SiteCookie {
                    domain: ".x.com".to_owned(),
                    include_subdomains: true,
                    path: "/".to_owned(),
                    secure: true,
                    expires: 0,
                    name: "auth_token".to_owned(),
                    value: "x_token".to_owned(),
                    http_only: true,
                }],
                1_700_000_000_000,
            )
            .unwrap();
        assert!(store.has_for_link("https://twitter.com/user/status/1"));
        assert!(store.has_for_link("https://mobile.x.com/user"));
    }
}
