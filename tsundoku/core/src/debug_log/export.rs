//! Debug log export (`Settings → Data & Maintenance → Debug Log → Export Log…`): time-range slicing preserving
//! multiline entries, unconditional secret stripping, five toggleable privacy redactions, an optional non-sensitive
//! App & Tools summary header, live preview truncation, and `.log` / Deflate `.zip` writers.

use std::borrow::Cow;
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::Path;
use std::sync::OnceLock;

use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::atomic_file::write_atomically;
use crate::bug_report::UserNames;
use crate::debug_log::{DebugLog, DebugLogMode, SENSITIVE_QUERY_KEYS};
use crate::local_time::LocalMoment;
use crate::rules::TakeBrowserAction;
use crate::settings::NO_LIMIT;

/// Maximum number of lines included in the in-modal live preview.
const MAX_PREVIEW_LINES: usize = 600;
/// Maximum number of bytes included in the in-modal live preview.
const MAX_PREVIEW_BYTES: usize = 64 * 1024;

/// Tool/app filenames that should stay readable even when hiding titles, filenames, and creators.
const PRESERVED_FILENAMES: &[&str] = &[
    "yt-dlp.exe",
    "gallery-dl.exe",
    "ffmpeg.exe",
    "ffprobe.exe",
    "deno.exe",
    "tsundoku.exe",
    "settings.json",
    "history.db",
    "archive.txt",
];

/// Time scope for debug log exports.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DebugLogExportRange {
    LastHour,
    Last24Hours,
    #[default]
    CurrentLog,
    AllKeptLogs,
}

/// Toggleable privacy redactions applied during debug log export.
/// Passwords, cookies, Authorization headers, tracker passkeys, and auth tokens are always stripped unconditionally.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct DebugLogPrivacyOptions {
    /// Masks `C:\Users\<name>\...` and local Windows/UNC paths into `<user>` / `<path>`.
    pub hide_paths: bool,
    /// Preserves scheme + host (`https://example.com/<redacted>`) while stripping paths, IDs, and query strings.
    pub redact_urls_to_domain: bool,
    /// Redacts quoted titles, media/archive filenames, and uploader/creator labels and handles.
    pub hide_titles_and_creators: bool,
    /// Redacts browser profile names/paths and Firefox/Zen container labels.
    pub hide_browser_profiles: bool,
    /// Masks IPv4/IPv6 addresses and proxy hostnames.
    pub redact_ips_and_proxies: bool,
}

impl Default for DebugLogPrivacyOptions {
    fn default() -> Self {
        Self {
            hide_paths: true,
            redact_urls_to_domain: true,
            hide_titles_and_creators: false,
            hide_browser_profiles: false,
            redact_ips_and_proxies: true,
        }
    }
}

/// Full configuration for previewing or saving a sanitized debug log export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct DebugLogExportOptions {
    pub range: DebugLogExportRange,
    pub include_summary: bool,
    pub privacy: DebugLogPrivacyOptions,
}

impl Default for DebugLogExportOptions {
    fn default() -> Self {
        Self {
            range: DebugLogExportRange::CurrentLog,
            include_summary: true,
            privacy: DebugLogPrivacyOptions::default(),
        }
    }
}

/// Output format for saved debug log exports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DebugLogExportFormat {
    Log,
    Zip,
}

/// Live preview payload returned to the Export Debug Log modal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DebugLogExportPreview {
    pub preview_text: String,
    pub truncated: bool,
    pub total_lines: u32,
    #[ts(type = "number")]
    pub total_bytes: u64,
    pub matched_entries: u32,
    pub suggested_name: String,
}

/// Non-sensitive app, OS, tool, and settings metadata optionally prepended to exports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugLogSummaryContext {
    pub app_version: String,
    pub portable: bool,
    pub windows_version: String,
    pub tools: Vec<(&'static str, Option<String>)>,
    pub yt_dlp_channel: String,
    pub libtorrent_version: String,
    pub debug_mode: DebugLogMode,
    pub debug_verbose: bool,
    pub downloads_at_once: u32,
    pub site_at_once: u32,
    pub rate_limit: Option<String>,
    pub watch_clipboard: bool,
    pub download_right_away: bool,
    pub browser_take: TakeBrowserAction,
    pub torrents_at_once: u32,
    pub torrent_dht: bool,
    pub torrent_require_encryption: bool,
    pub torrent_proxy_configured: bool,
    /// `"Automatic"`, `"Manual"`, or `"None"` — never profile or container names.
    pub cookies_mode: String,
    pub long_paths_enabled: bool,
}

struct LogEntry {
    moment: Option<LocalMoment>,
    text: String,
}

fn compile(slot: &'static OnceLock<Regex>, pattern: &'static str) -> &'static Regex {
    slot.get_or_init(|| Regex::new(pattern).expect("static export redaction regex is valid"))
}

fn parse_entries(raw: &str) -> Vec<LogEntry> {
    let mut entries: Vec<LogEntry> = Vec::new();
    for line in raw.lines() {
        if let Some(moment) = LocalMoment::parse_prefix(line) {
            entries.push(LogEntry {
                moment: Some(moment),
                text: line.to_owned(),
            });
        } else if let Some(last) = entries.last_mut() {
            last.text.push('\n');
            last.text.push_str(line);
        } else {
            entries.push(LogEntry {
                moment: None,
                text: line.to_owned(),
            });
        }
    }
    entries
}

fn read_filtered_entries(
    log: &DebugLog,
    range: DebugLogExportRange,
    now: LocalMoment,
) -> Vec<LogEntry> {
    let paths = match range {
        DebugLogExportRange::CurrentLog => log.latest().into_iter().collect::<Vec<_>>(),
        DebugLogExportRange::LastHour
        | DebugLogExportRange::Last24Hours
        | DebugLogExportRange::AllKeptLogs => log.all_logs(),
    };

    let cutoff = match range {
        DebugLogExportRange::LastHour => Some(now.minus_hours(1)),
        DebugLogExportRange::Last24Hours => Some(now.minus_hours(24)),
        DebugLogExportRange::CurrentLog | DebugLogExportRange::AllKeptLogs => None,
    };

    let mut collected = Vec::new();
    for path in paths {
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        for entry in parse_entries(&raw) {
            if let Some(min_moment) = cutoff {
                if entry.moment.is_some_and(|moment| moment >= min_moment) {
                    collected.push(entry);
                }
            } else {
                collected.push(entry);
            }
        }
    }
    collected
}

fn format_at_once(value: u32) -> String {
    if value == NO_LIMIT {
        "Unlimited".to_owned()
    } else {
        value.to_string()
    }
}

fn format_debug_mode(mode: DebugLogMode) -> &'static str {
    match mode {
        DebugLogMode::Off => "Off",
        DebugLogMode::On => "On",
        DebugLogMode::Advanced => "Advanced",
    }
}

fn format_on_off(value: bool) -> &'static str {
    if value { "On" } else { "Off" }
}

/// Builds the concise, non-sensitive summary header block.
pub fn format_summary_header(summary: &DebugLogSummaryContext) -> String {
    let build_kind = if summary.portable {
        "portable"
    } else {
        "installed"
    };
    let mut lines = vec![
        "=== Tsundoku Debug Log Export ===".to_owned(),
        format!("App: Tsundoku {} ({build_kind})", summary.app_version),
        format!("OS: {}", summary.windows_version),
        format!(
            "Debug Log: {} (Verbose: {})",
            format_debug_mode(summary.debug_mode),
            format_on_off(summary.debug_verbose)
        ),
        format!(
            "Windows Long Paths: {}",
            format_on_off(summary.long_paths_enabled)
        ),
        "Tools:".to_owned(),
    ];
    for (name, version) in &summary.tools {
        let version_text = version.as_deref().unwrap_or("not set up or unavailable");
        let suffix = if *name == "yt-dlp" && !summary.yt_dlp_channel.is_empty() {
            format!(" (channel: {})", summary.yt_dlp_channel)
        } else {
            String::new()
        };
        lines.push(format!("  {name}: {version_text}{suffix}"));
    }
    lines.push(format!("  libtorrent: {}", summary.libtorrent_version));
    lines.push("Settings:".to_owned());
    lines.push(format!(
        "  Downloads at Once: {}, Per Site: {}, Speed Limit: {}",
        format_at_once(summary.downloads_at_once),
        format_at_once(summary.site_at_once),
        summary.rate_limit.as_deref().unwrap_or("None")
    ));
    lines.push(format!(
        "  Watch Clipboard: {}, Download Right Away: {}, Browser Hand-Over: {}",
        format_on_off(summary.watch_clipboard),
        format_on_off(summary.download_right_away),
        summary.browser_take.label()
    ));
    lines.push(format!(
        "  Torrents at Once: {}, DHT: {}, Require Encryption: {}, Proxy: {}",
        format_at_once(summary.torrents_at_once),
        format_on_off(summary.torrent_dht),
        format_on_off(summary.torrent_require_encryption),
        if summary.torrent_proxy_configured {
            "Configured"
        } else {
            "None"
        }
    ));
    lines.push(format!("  Cookies Mode: {}", summary.cookies_mode));
    lines.push("=================================".to_owned());
    lines.join("\n")
}

fn is_already_masked(raw: &str) -> bool {
    let trimmed = raw.trim().trim_matches(['"', '\'']);
    trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("redacted")
        || trimmed.eq_ignore_ascii_case("<redacted>")
        || trimmed.eq_ignore_ascii_case("<password>")
        || trimmed.eq_ignore_ascii_case("<token>")
        || trimmed.eq_ignore_ascii_case("<profile>")
        || trimmed.eq_ignore_ascii_case("<container>")
        || trimmed.eq_ignore_ascii_case("<proxy>")
        || trimmed.eq_ignore_ascii_case("null")
}

fn split_url_trailing_punctuation(raw: &str) -> (&str, &str) {
    let trimmed = raw.trim_end_matches([',', '.', ';', ')', ']', '"', '\'']);
    (trimmed, &raw[trimmed.len()..])
}

fn is_sensitive_export_query_key(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    SENSITIVE_QUERY_KEYS.contains(&lower.as_str())
        || matches!(
            lower.as_str(),
            "refresh_token"
                | "oauth_token"
                | "auth_token"
                | "client_secret"
                | "pk"
                | "pid"
                | "torrent_pass"
        )
}

fn redact_tracker_passkey_in_str(raw: &str) -> String {
    static PASSKEY_AFTER: OnceLock<Regex> = OnceLock::new();
    static PASSKEY_BEFORE: OnceLock<Regex> = OnceLock::new();
    static ENCODED_AFTER: OnceLock<Regex> = OnceLock::new();
    static ENCODED_BEFORE: OnceLock<Regex> = OnceLock::new();
    static ENCODED_QUERY: OnceLock<Regex> = OnceLock::new();

    let after = compile(
        &PASSKEY_AFTER,
        r"(?i)(/(?:announce|scrape|passkey)/)[A-Za-z0-9]{16,}",
    )
    .replace_all(raw, "${1}<redacted>");
    let before = compile(
        &PASSKEY_BEFORE,
        r"(?i)/[A-Fa-f0-9]{24,}(/(?:announce|scrape)(?:$|[/?#]))",
    )
    .replace_all(&after, "/<redacted>${1}");
    let enc_after = compile(
        &ENCODED_AFTER,
        r"(?i)(%2f(?:announce|scrape|passkey)%2f)[A-Za-z0-9]{16,}",
    )
    .replace_all(&before, "${1}<redacted>");
    let enc_before = compile(
        &ENCODED_BEFORE,
        r"(?i)%2f[A-Fa-f0-9]{24,}(%2f(?:announce|scrape)(?:$|[%/?#&]))",
    )
    .replace_all(&enc_after, "%2f<redacted>${1}");
    compile(
        &ENCODED_QUERY,
        r"(?i)((?:%3f|%26)(?:token|passkey|key|apikey|api_key|auth|sig|signature|cookie|cookies|password|secret|access_token|refresh_token|session|sid|phpsessid|pk|pid|torrent_pass)%3d)[^&#%]+",
    )
    .replace_all(&enc_before, "${1}<redacted>")
    .into_owned()
}

fn redact_url_secrets(raw_url: &str) -> String {
    static USERINFO: OnceLock<Regex> = OnceLock::new();
    let with_userinfo_masked =
        compile(&USERINFO, r"(?i)^(https?://)([^/@\s]+)@").replace(raw_url, "${1}<redacted>@");
    let with_passkey_masked = redact_tracker_passkey_in_str(&with_userinfo_masked);

    let Some(q_idx) = with_passkey_masked.find('?') else {
        return with_passkey_masked;
    };
    let base = &with_passkey_masked[..q_idx];
    let after_q = &with_passkey_masked[q_idx + 1..];
    let (query, fragment) = match after_q.find('#') {
        Some(f_idx) => (&after_q[..f_idx], &after_q[f_idx..]),
        None => (after_q, ""),
    };

    let mut rebuilt = Vec::new();
    for pair in query.split('&') {
        if let Some((key, value)) = pair.split_once('=') {
            if is_sensitive_export_query_key(key) && !is_already_masked(value) {
                rebuilt.push(format!("{key}=<redacted>"));
            } else if key.eq_ignore_ascii_case("tr") {
                rebuilt.push(format!("{key}={}", redact_tracker_passkey_in_str(value)));
            } else {
                rebuilt.push(pair.to_owned());
            }
        } else {
            rebuilt.push(pair.to_owned());
        }
    }
    format!("{base}?{}{fragment}", rebuilt.join("&"))
}

fn redact_unconditional_secrets(text: &str) -> String {
    static AUTH_HEADERS: OnceLock<Regex> = OnceLock::new();
    static BEARER: OnceLock<Regex> = OnceLock::new();
    static JWT: OnceLock<Regex> = OnceLock::new();
    static KNOWN_TOKENS: OnceLock<Regex> = OnceLock::new();
    static CLI_SECRETS: OnceLock<Regex> = OnceLock::new();
    static KV_SECRETS: OnceLock<Regex> = OnceLock::new();
    static URLS: OnceLock<Regex> = OnceLock::new();
    static MAGNETS: OnceLock<Regex> = OnceLock::new();

    // 1. HTTP secret headers
    let out = compile(
        &AUTH_HEADERS,
        r"(?im)(^|\s)((?:authorization|proxy-authorization|x-api-key|x-auth-token|cookie|set-cookie)\s*:\s*)([^\r\n]+)",
    )
    .replace_all(text, |caps: &Captures<'_>| {
        let prefix = &caps[1];
        let header = &caps[2];
        let value = &caps[3];
        if is_already_masked(value) {
            caps[0].to_owned()
        } else {
            format!("{prefix}{header}<redacted>")
        }
    });

    // 2. Bearer tokens, JWTs, and common API tokens
    let out = compile(&BEARER, r"(?i)\b(bearer)\s+[A-Za-z0-9._~+/=-]{8,}")
        .replace_all(&out, "${1} <redacted>");
    let out = compile(
        &JWT,
        r"\beyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{6,}\b",
    )
    .replace_all(&out, "<token>");
    let out = compile(
        &KNOWN_TOKENS,
        r"\b(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|xox[abprs]-[A-Za-z0-9-]{16,})\b",
    )
    .replace_all(&out, "<token>");

    // 3. CLI secret flags
    let out = compile(
        &CLI_SECRETS,
        r#"(?i)(--(?:password|video-password|ap-password|proxy-password|token|access-token|auth-token|api-key|passkey|oauth-token))(=|\s+)("[^"]*"|'[^']*'|[^\s"']+)"#,
    )
    .replace_all(&out, |caps: &Captures<'_>| {
        let flag = &caps[1];
        let sep = &caps[2];
        let value = &caps[3];
        if is_already_masked(value) {
            caps[0].to_owned()
        } else if value.starts_with('"') && value.ends_with('"') {
            format!("{flag}{sep}\"<redacted>\"")
        } else {
            format!("{flag}{sep}<redacted>")
        }
    });

    // 4. URLs (credentials, sensitive query values, tracker passkeys)
    let out =
        compile(&URLS, r#"https?://[^\s"'<>\)\]]+"#).replace_all(&out, |caps: &Captures<'_>| {
            let (url, suffix) = split_url_trailing_punctuation(&caps[0]);
            format!("{}{suffix}", redact_url_secrets(url))
        });
    let out =
        compile(&MAGNETS, r#"magnet:\?[^\s"'<>\)\]]+"#).replace_all(&out, |caps: &Captures<'_>| {
            let (url, suffix) = split_url_trailing_punctuation(&caps[0]);
            format!("{}{suffix}", redact_url_secrets(url))
        });

    // 5. Key/value & JSON secret assignments
    let out = compile(
        &KV_SECRETS,
        r#"(?i)(\b"?(?:password|passwd|pwd|passkey|auth_token|access_token|refresh_token|api_key|apikey|client_secret|secret|cookie|cookies|session_id|phpsessid|csrf_token|oauth_token)"?\s*[:=]\s*)("[^"]*"|'[^']*'|[^\s,;&}"'\)]+)"#,
    )
    .replace_all(&out, |caps: &Captures<'_>| {
        let prefix = &caps[1];
        let value = &caps[2];
        if is_already_masked(value) {
            caps[0].to_owned()
        } else if value.starts_with('"') && value.ends_with('"') {
            format!("{prefix}\"<redacted>\"")
        } else if value.starts_with('\'') && value.ends_with('\'') {
            format!("{prefix}'<redacted>'")
        } else {
            format!("{prefix}<redacted>")
        }
    });

    out.into_owned()
}

fn mask_browser_cookie_spec(spec: &str) -> String {
    let quote = if spec.starts_with('"') && spec.ends_with('"') && spec.len() >= 2 {
        Some('"')
    } else if spec.starts_with('\'') && spec.ends_with('\'') && spec.len() >= 2 {
        Some('\'')
    } else {
        None
    };
    let inner = match quote {
        Some(_) => &spec[1..spec.len() - 1],
        None => spec,
    };

    let (base_and_profile, container_part) = match inner.split_once("::") {
        Some((left, _)) => (left, Some("::<container>")),
        None => (inner, None),
    };
    let masked_left = match base_and_profile.split_once(':') {
        Some((browser, _)) => format!("{browser}:<profile>"),
        None => base_and_profile.to_owned(),
    };
    let masked = match container_part {
        Some(suffix) => format!("{masked_left}{suffix}"),
        None => masked_left,
    };
    match quote {
        Some(q) => format!("{q}{masked}{q}"),
        None => masked,
    }
}

fn redact_browser_profiles(text: &str) -> String {
    static COOKIE_FLAG: OnceLock<Regex> = OnceLock::new();
    static PROBE_LINE: OnceLock<Regex> = OnceLock::new();
    static COOKIES_FOR: OnceLock<Regex> = OnceLock::new();
    static SIGNED_IN: OnceLock<Regex> = OnceLock::new();
    static PROFILE_WORD: OnceLock<Regex> = OnceLock::new();
    static CONTAINER_KV: OnceLock<Regex> = OnceLock::new();
    static CONTAINER_QUOTED: OnceLock<Regex> = OnceLock::new();
    static FIREFOX_CONTAINER_ID: OnceLock<Regex> = OnceLock::new();
    static PROFILE_PATH: OnceLock<Regex> = OnceLock::new();

    let out = compile(
        &COOKIE_FLAG,
        r#"(?i)(--cookies-from-browser(?:=|\s+))("[^"]*"|'[^']*'|[^\s"']+)"#,
    )
    .replace_all(text, |caps: &Captures<'_>| {
        format!("{}{}", &caps[1], mask_browser_cookie_spec(&caps[2]))
    });

    let out = compile(
        &PROBE_LINE,
        r"(?i)(Probe\s+[A-Za-z0-9 ]+?\s*\()([^)\r\n]+)(\)\s*:)",
    )
    .replace_all(&out, |caps: &Captures<'_>| {
        format!("{}<profile>{}", &caps[1], &caps[3])
    });

    let out = compile(
        &COOKIES_FOR,
        r"(?i)(Cookies for\s+[^\s:]+\s*:\s*[A-Za-z0-9 ]+?\s*\()([^)\r\n]+)(\))",
    )
    .replace_all(&out, |caps: &Captures<'_>| {
        format!("{}<profile>{}", &caps[1], &caps[3])
    });

    let out = compile(&SIGNED_IN, r"(?i)(signed in\s*\()([^)\r\n]+)(\))")
        .replace_all(&out, "${1}<profile>${3}");

    let out = compile(
        &PROFILE_WORD,
        r#"(?i)(\bprofile\s+)(?:"([^"]+)"|'([^']+)'|\u{201c}([^\u{201d}]+)\u{201d})"#,
    )
    .replace_all(&out, "${1}\"<profile>\"");

    let out = compile(
        &CONTAINER_KV,
        r#"(?i)(\bcontainer\s*[:=]\s*)("[^"]*"|'[^']*'|\u{201c}[^\u{201d}]+\u{201d}|[^\s,;\)\]]+)"#,
    )
    .replace_all(&out, "${1}<container>");

    let out = compile(
        &CONTAINER_QUOTED,
        r#"(?i)(\bcontainer\s+)(?:"[^"]*"|'[^']*'|\u{201c}[^\u{201d}]+\u{201d})"#,
    )
    .replace_all(&out, "${1}\"<container>\"");

    let out = compile(&FIREFOX_CONTAINER_ID, r"(?i)\bfirefox-container-\d+\b")
        .replace_all(&out, "<container>");

    let out = compile(
        &PROFILE_PATH,
        r#"([\\/]{1,2}(?:Profiles|User Data)[\\/]{1,2})([^\\/\r\n"']+)"#,
    )
    .replace_all(&out, "${1}<profile>");

    out.into_owned()
}

fn is_preserved_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    PRESERVED_FILENAMES.contains(&lower.as_str())
        || (lower.starts_with("debug log ") && lower.ends_with(".log"))
}

fn redact_titles_and_creators(text: &str) -> String {
    static TYPOGRAPHIC_QUOTED: OnceLock<Regex> = OnceLock::new();
    static JSON_FIELDS: OnceLock<Regex> = OnceLock::new();
    static TEXT_LABELS: OnceLock<Regex> = OnceLock::new();
    static HANDLES: OnceLock<Regex> = OnceLock::new();
    static MAGNET_DN: OnceLock<Regex> = OnceLock::new();
    static QUOTED_MEDIA: OnceLock<Regex> = OnceLock::new();
    static PATH_MEDIA: OnceLock<Regex> = OnceLock::new();
    static BARE_MEDIA: OnceLock<Regex> = OnceLock::new();

    // Typographic quoted titles (used by debug_log::described_video).
    let out = compile(&TYPOGRAPHIC_QUOTED, r"\u{201c}[^\u{201d}\r\n]+\u{201d}")
        .replace_all(text, "\u{201c}<title>\u{201d}");

    // JSON title / creator / filename fields.
    let out = compile(
        &JSON_FIELDS,
        r#"(?i)("(?:title|fulltitle|uploader|uploader_id|channel|creator|author|artist|filename|file_name)"\s*:\s*)"((?:\\.|[^"\\])*)""#,
    )
    .replace_all(&out, "${1}\"<redacted>\"");

    // Plain-text labels.
    let out = compile(
        &TEXT_LABELS,
        r#"(?i)(\b(?:title|uploader|creator|author|channel|artist)\s*[:=]\s*)("[^"]*"|'[^']*'|[^\r\n,;]+)"#,
    )
    .replace_all(&out, "${1}<redacted>");

    // Creator handles (not emails).
    let out = compile(&HANDLES, r#"(^|[\s(\["'])@[A-Za-z0-9_.-]{2,32}"#)
        .replace_all(&out, "${1}@<creator>");

    // Magnet display names (`dn=`).
    let out = compile(&MAGNET_DN, r"(?i)([?&]dn=)[^&#\s]+").replace_all(&out, "${1}<title>");

    // Filenames (media, archives, documents, torrents, subtitles).
    let out = compile(
        &QUOTED_MEDIA,
        r#"(?i)(["'])([^"'\\/\r\n]+)\.((?:mp4|mkv|webm|mov|avi|flv|wmv|m4v|mp3|m4a|flac|wav|ogg|opus|aac|jpg|jpeg|png|webp|gif|avif|bmp|zip|7z|rar|tar|gz|pdf|epub|cbz|cbr|torrent|srt|vtt|ass))(["'])"#,
    )
    .replace_all(&out, |caps: &Captures<'_>| {
        let full = format!("{}.{}", &caps[2], &caps[3]);
        if is_preserved_filename(&full) {
            caps[0].to_owned()
        } else {
            format!("{}<filename>.{}{}", &caps[1], &caps[3], &caps[4])
        }
    });

    let out = compile(
        &PATH_MEDIA,
        r#"(?i)([\\/])([^\\/\r\n:"'*?<>|]+)\.((?:mp4|mkv|webm|mov|avi|flv|wmv|m4v|mp3|m4a|flac|wav|ogg|opus|aac|jpg|jpeg|png|webp|gif|avif|bmp|zip|7z|rar|tar|gz|pdf|epub|cbz|cbr|torrent|srt|vtt|ass))\b"#,
    )
    .replace_all(&out, |caps: &Captures<'_>| {
        let full = format!("{}.{}", &caps[2], &caps[3]);
        if is_preserved_filename(&full) {
            caps[0].to_owned()
        } else {
            format!("{}<filename>.{}", &caps[1], &caps[3])
        }
    });

    let out = compile(
        &BARE_MEDIA,
        r#"(?i)\b([^\\/\s"'<>|*?:\r\n]+)\.((?:mp4|mkv|webm|mov|avi|flv|wmv|m4v|mp3|m4a|flac|wav|ogg|opus|aac|jpg|jpeg|png|webp|gif|avif|bmp|zip|7z|rar|tar|gz|pdf|epub|cbz|cbr|torrent|srt|vtt|ass))\b"#,
    )
    .replace_all(&out, |caps: &Captures<'_>| {
        let full = format!("{}.{}", &caps[1], &caps[2]);
        if is_preserved_filename(&full) || &caps[1] == "<filename>" {
            caps[0].to_owned()
        } else {
            format!("<filename>.{}", &caps[2])
        }
    });

    out.into_owned()
}

fn redact_url_to_domain_only(raw_url: &str) -> String {
    let Ok(parsed) = reqwest::Url::parse(raw_url) else {
        return raw_url.to_owned();
    };
    let Some(host) = parsed.host_str() else {
        return raw_url.to_owned();
    };
    let scheme = parsed.scheme();
    let port = parsed.port().map_or_else(String::new, |p| format!(":{p}"));
    let has_extra = parsed.path() != "/" || parsed.query().is_some() || parsed.fragment().is_some();
    if has_extra {
        format!("{scheme}://{host}{port}/<redacted>")
    } else {
        format!("{scheme}://{host}{port}/")
    }
}

fn redact_urls_to_domain(text: &str) -> String {
    static URLS: OnceLock<Regex> = OnceLock::new();
    static MAGNETS: OnceLock<Regex> = OnceLock::new();

    let out = compile(
        &URLS,
        r#"https?://(?:<redacted>|<filename>|<title>|<creator>|[^\s"'<>\)\]])+"#,
    )
    .replace_all(text, |caps: &Captures<'_>| {
        let (url, suffix) = split_url_trailing_punctuation(&caps[0]);
        format!("{}{suffix}", redact_url_to_domain_only(url))
    });
    compile(
        &MAGNETS,
        r#"magnet:\?(?:<redacted>|<filename>|<title>|<creator>|[^\s"'<>\)\]])+"#,
    )
    .replace_all(&out, |caps: &Captures<'_>| {
        let (_, suffix) = split_url_trailing_punctuation(&caps[0]);
        format!("magnet:?<redacted>{suffix}")
    })
    .into_owned()
}

fn is_version_prefix(before: &str) -> bool {
    let lower = before.to_ascii_lowercase();
    if lower.ends_with('v') {
        let prev = lower[..lower.len() - 1].chars().next_back();
        if prev.is_none_or(|ch| !ch.is_ascii_alphanumeric()) {
            return true;
        }
    }
    const VERSION_PREFIXES: &[&str] = &[
        "version ",
        "version=",
        "version: ",
        "build ",
        "build=",
        "libtorrent ",
        "yt-dlp ",
        "ffmpeg ",
        "deno ",
        "gallery-dl ",
        "tsundoku ",
    ];
    VERSION_PREFIXES
        .iter()
        .any(|prefix| lower.ends_with(prefix))
}

fn is_valid_ipv6_token(token: &str) -> bool {
    if !token.contains(':') {
        return false;
    }
    if token.contains("::") {
        return token.split("::").count() == 2
            && token
                .chars()
                .all(|ch| ch.is_ascii_hexdigit() || ch == ':' || ch == '.');
    }
    let parts: Vec<&str> = token.split(':').collect();
    // Require at least 4 groups so HH:MM:SS timestamps (3 groups) never match.
    parts.len() >= 4
        && parts.iter().all(|part| {
            !part.is_empty() && part.len() <= 4 && part.chars().all(|c| c.is_ascii_hexdigit())
        })
}

fn redact_ips_and_proxies(text: &str) -> String {
    static PROXY_FLAG: OnceLock<Regex> = OnceLock::new();
    static PROXY_KV: OnceLock<Regex> = OnceLock::new();
    static SOCKS_URL: OnceLock<Regex> = OnceLock::new();
    static BRACKETED_IPV6: OnceLock<Regex> = OnceLock::new();
    static IPV6: OnceLock<Regex> = OnceLock::new();
    static IPV4: OnceLock<Regex> = OnceLock::new();

    let out = compile(
        &PROXY_FLAG,
        r#"(?i)(--proxy(?:=|\s+))("[^"]*"|'[^']*'|[^\s"']+)"#,
    )
    .replace_all(text, "${1}<proxy>");

    let out = compile(
        &PROXY_KV,
        r#"(?i)(\bproxy\s*[:=]\s*)("[^"]*"|'[^']*'|[^\s,;}"']+)"#,
    )
    .replace_all(&out, |caps: &Captures<'_>| {
        let value = caps[2].trim();
        if value.eq_ignore_ascii_case("none")
            || value.eq_ignore_ascii_case("configured")
            || value.eq_ignore_ascii_case("off")
            || value.eq_ignore_ascii_case("on")
            || is_already_masked(value)
        {
            caps[0].to_owned()
        } else {
            format!("{}<proxy>", &caps[1])
        }
    });

    let out = compile(
        &SOCKS_URL,
        r"(?i)\b(socks5h?|socks4a?)://(?:[^\s/@]+@)?[^\s/:]+(?::\d+)?",
    )
    .replace_all(&out, "${1}://<proxy>");

    let out = compile(&BRACKETED_IPV6, r"\[([0-9A-Fa-f:.]+)\](?::\d{1,5})?").replace_all(
        &out,
        |caps: &Captures<'_>| {
            if is_valid_ipv6_token(&caps[1]) {
                "[<ip>]".to_owned()
            } else {
                caps[0].to_owned()
            }
        },
    );

    let out = compile(
        &IPV6,
        r"(^|[\s(\[=:,;])((?:[0-9A-Fa-f]{0,4}:){2,7}[0-9A-Fa-f]{0,4})($|[\s)\],;])",
    )
    .replace_all(&out, |caps: &Captures<'_>| {
        let candidate = &caps[2];
        if is_valid_ipv6_token(candidate) {
            format!("{}<ip>{}", &caps[1], &caps[3])
        } else {
            caps[0].to_owned()
        }
    });

    // IPv4 with context check so version numbers (`v1.2.3.4`, `build 10.0.26100.4061`) stay readable.
    let ipv4_re = compile(
        &IPV4,
        r"\b(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})(?::\d{1,5})?\b",
    );
    let source = out.as_ref();
    let mut result = String::with_capacity(source.len());
    let mut last_end = 0;
    for caps in ipv4_re.captures_iter(source) {
        let whole = caps.get(0).expect("group 0 exists");
        result.push_str(&source[last_end..whole.start()]);
        let valid_octets = (1..=4).all(|idx| caps[idx].parse::<u8>().is_ok());
        let before = &source[..whole.start()];
        let after = &source[whole.end()..];
        let part_of_longer_dotted = before.ends_with('.') || after.starts_with('.');
        if valid_octets && !part_of_longer_dotted && !is_version_prefix(before) {
            result.push_str("<ip>");
        } else {
            result.push_str(whole.as_str());
        }
        last_end = whole.end();
    }
    result.push_str(&source[last_end..]);
    result
}

fn redact_paths(text: &str, user: &UserNames) -> String {
    static FILE_URI: OnceLock<Regex> = OnceLock::new();
    static USERS_PATH: OnceLock<Regex> = OnceLock::new();
    static QUOTED_WIN_PATH: OnceLock<Regex> = OnceLock::new();
    static UNC_PATH: OnceLock<Regex> = OnceLock::new();
    static UNQUOTED_WIN_PATH: OnceLock<Regex> = OnceLock::new();

    // First blank the running Windows user's folder and standalone username (`>= 3` chars).
    let out = user.blank(text);

    // Mask `file:///C:/...` URIs.
    let out = compile(&FILE_URI, r#"file:///[A-Za-z]:/[^\s"'<>\)\]]+"#)
        .replace_all(&out, "file:///<path>");

    // Mask any `C:\Users\<any_name>` (and trailing segments into `C:\Users\<user>\<path>`).
    let out = compile(
        &USERS_PATH,
        r#"(?i)([A-Za-z]:(?:\\\\|\\|/)Users(?:\\\\|\\|/))(<user>|[^\\/\s"'<>|*?,;\)\]]+)((?:\\\\|\\|/)[^\s"'<>|*?,;\)\]]+)?"#,
    )
    .replace_all(&out, |caps: &Captures<'_>| {
        let prefix = &caps[1];
        let sep = if prefix.contains("\\\\") {
            "\\\\"
        } else if prefix.contains('/') {
            "/"
        } else {
            "\\"
        };
        let rest = caps.get(3).map_or("", |m| m.as_str());
        if rest.is_empty() {
            format!("{prefix}<user>")
        } else {
            format!("{prefix}<user>{sep}<path>")
        }
    });

    // Mask quoted Windows drive paths (`"D:\My Videos\file.mp4"`), preserving `C:\Users\<user>`.
    let out = compile(&QUOTED_WIN_PATH, r#""([A-Za-z]:(?:\\\\|\\|/)[^"\r\n]+)""#).replace_all(
        &out,
        |caps: &Captures<'_>| {
            let inner = &caps[1];
            let lower = inner.to_ascii_lowercase();
            if lower.contains("users\\<user>")
                || lower.contains("users/<user>")
                || lower.contains("users\\\\<user>")
            {
                caps[0].to_owned()
            } else {
                "\"<path>\"".to_owned()
            }
        },
    );

    // Mask UNC paths (`\\server\share\...`).
    let out = compile(
        &UNC_PATH,
        r#"\\\\[^\\/\s"'<>|*?,;]+\\[^\\/\s"'<>|*?,;]+(?:\\[^\s"'<>|*?,;\)\]]*)?"#,
    )
    .replace_all(&out, "<path>");

    // Mask unquoted Windows drive paths (including spaces inside folder segments followed by `\` or `/`).
    let out = compile(
        &UNQUOTED_WIN_PATH,
        r#"\b[A-Za-z]:(?:\\\\|\\|/)(?:(?:<[a-z]+>|[^\\/\s"'<>|*?,;\)\]]+)(?: [A-Za-z0-9_.\-()]+)*(?:\\\\|\\|/))*((?:<[a-z]+>|[^\s"'<>|*?,;\)\]]+))"#,
    )
    .replace_all(&out, |caps: &Captures<'_>| {
        let matched = &caps[0];
        let lower = matched.to_ascii_lowercase();
        if lower.contains("users\\<user>")
            || lower.contains("users/<user>")
            || lower.contains("users\\\\<user>")
        {
            matched.to_owned()
        } else {
            "<path>".to_owned()
        }
    });

    out.into_owned()
}

/// Applies unconditional secret redaction and the five optional privacy toggles to raw log text.
pub fn sanitize_log_text(raw: &str, privacy: DebugLogPrivacyOptions, user: &UserNames) -> String {
    let mut text = redact_unconditional_secrets(raw);
    if privacy.hide_browser_profiles {
        text = redact_browser_profiles(&text);
    }
    if privacy.hide_titles_and_creators {
        text = redact_titles_and_creators(&text);
    }
    if privacy.redact_urls_to_domain {
        text = redact_urls_to_domain(&text);
    }
    if privacy.redact_ips_and_proxies {
        text = redact_ips_and_proxies(&text);
    }
    if privacy.hide_paths {
        text = redact_paths(&text, user);
    }
    text
}

fn truncate_preview(full: &str) -> (Cow<'_, str>, bool) {
    let mut bytes = 0usize;
    let mut lines = 0usize;
    for (idx, line) in full.split_inclusive('\n').enumerate() {
        let next_bytes = bytes + line.len();
        if idx >= MAX_PREVIEW_LINES || (idx > 0 && next_bytes > MAX_PREVIEW_BYTES) {
            return (Cow::Borrowed(full[..bytes].trim_end_matches('\n')), true);
        }
        bytes = next_bytes;
        lines += 1;
    }
    if lines == 0 && full.len() > MAX_PREVIEW_BYTES {
        let mut end = MAX_PREVIEW_BYTES;
        while !full.is_char_boundary(end) {
            end -= 1;
        }
        return (Cow::Borrowed(&full[..end]), true);
    }
    (Cow::Borrowed(full), false)
}

fn count_lines(text: &str) -> u32 {
    if text.is_empty() {
        0
    } else {
        text.lines().count().min(u32::MAX as usize) as u32
    }
}

fn build_export_parts(
    log: &DebugLog,
    options: DebugLogExportOptions,
    summary: &DebugLogSummaryContext,
    user: &UserNames,
    now: LocalMoment,
) -> (String, u32) {
    let entries = read_filtered_entries(log, options.range, now);
    let matched_entries = entries.len().min(u32::MAX as usize) as u32;
    let raw_body = entries
        .into_iter()
        .map(|entry| entry.text)
        .collect::<Vec<_>>()
        .join("\n");
    let sanitized_body = sanitize_log_text(&raw_body, options.privacy, user);

    let full = match (options.include_summary, sanitized_body.is_empty()) {
        (true, true) => format_summary_header(summary),
        (true, false) => format!("{}\n\n{sanitized_body}", format_summary_header(summary)),
        (false, _) => sanitized_body,
    };
    (full, matched_entries)
}

/// Produces the complete sanitized debug log export string at `now`.
pub(super) fn build_export_at(
    log: &DebugLog,
    options: DebugLogExportOptions,
    summary: &DebugLogSummaryContext,
    user: &UserNames,
    now: LocalMoment,
) -> String {
    build_export_parts(log, options, summary, user, now).0
}

/// Produces the live preview payload (with truncated display text if large, and full line/byte totals) at `now`.
pub(super) fn preview_export_at(
    log: &DebugLog,
    options: DebugLogExportOptions,
    summary: &DebugLogSummaryContext,
    user: &UserNames,
    now: LocalMoment,
) -> DebugLogExportPreview {
    let (full, matched_entries) = build_export_parts(log, options, summary, user, now);
    let total_lines = count_lines(&full);
    let total_bytes = full.len() as u64;
    let (preview_text, truncated) = truncate_preview(&full);
    DebugLogExportPreview {
        preview_text: preview_text.into_owned(),
        truncated,
        total_lines,
        total_bytes,
        matched_entries,
        suggested_name: format!("tsundoku-debug-log-{}", now.day),
    }
}

/// Writes the sanitized debug log export to `path` as plain UTF-8 `.log` or a Deflate-compressed `.zip`.
pub fn write_export_file(
    path: &Path,
    content: &str,
    format: DebugLogExportFormat,
    entry_name: &str,
) -> io::Result<()> {
    match format {
        DebugLogExportFormat::Log => write_atomically(path, content.as_bytes()),
        DebugLogExportFormat::Zip => {
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)?;
            }
            let file = File::create(path)?;
            let mut zip = ZipWriter::new(file);
            let options =
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            zip.start_file(entry_name, options)
                .map_err(io::Error::other)?;
            zip.write_all(content.as_bytes())?;
            zip.finish().map_err(io::Error::other)?;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;
    use std::path::PathBuf;

    use zip::ZipArchive;

    use super::*;
    use crate::debug_log::{Area, DebugLogSettings, INDENT, line};
    use crate::local_time::Day;

    fn test_user() -> UserNames {
        UserNames::new(Some(PathBuf::from(r"C:\Users\Alice")), ["Alice".to_owned()])
    }

    fn test_summary() -> DebugLogSummaryContext {
        DebugLogSummaryContext {
            app_version: "0.2.228".to_owned(),
            portable: false,
            windows_version: "Windows 11 Pro 24H2 (build 26100.4061)".to_owned(),
            tools: vec![
                ("yt-dlp", Some("2026.12.01".to_owned())),
                ("gallery-dl", Some("1.30.0".to_owned())),
                ("ffmpeg", Some("7.1".to_owned())),
                ("Deno", None),
            ],
            yt_dlp_channel: "stable".to_owned(),
            libtorrent_version: "2.0.11".to_owned(),
            debug_mode: DebugLogMode::Advanced,
            debug_verbose: true,
            downloads_at_once: 3,
            site_at_once: NO_LIMIT,
            rate_limit: Some("10M".to_owned()),
            watch_clipboard: true,
            download_right_away: false,
            browser_take: TakeBrowserAction::Take,
            torrents_at_once: 2,
            torrent_dht: true,
            torrent_require_encryption: false,
            torrent_proxy_configured: true,
            cookies_mode: "Automatic".to_owned(),
            long_paths_enabled: true,
        }
    }

    fn moment(day_text: &str, hour: u32, minute: u32) -> LocalMoment {
        LocalMoment {
            day: Day::parse(day_text).unwrap(),
            milliseconds: ((hour * 60 + minute) * 60) * 1000,
        }
    }

    fn all_off() -> DebugLogPrivacyOptions {
        DebugLogPrivacyOptions {
            hide_paths: false,
            redact_urls_to_domain: false,
            hide_titles_and_creators: false,
            hide_browser_profiles: false,
            redact_ips_and_proxies: false,
        }
    }

    #[test]
    fn slices_ranges_across_logs_and_keeps_multiline_entries_grouped() {
        let dir = tempfile::tempdir().unwrap();
        let log = DebugLog::new(
            dir.path().join("debug"),
            DebugLogSettings {
                mode: DebugLogMode::Advanced,
                began: Some("2026-12-06".to_owned()),
                verbose: false,
            },
        );
        log.write_at(
            moment("2026-12-08", 12, 0),
            Area::App,
            format_args!("older week entry"),
        );
        log.write_at(
            moment("2026-12-13", 10, 0),
            Area::Downloads,
            format_args!("yesterday-ish entry"),
        );
        log.write_at(
            moment("2026-12-14", 11, 15),
            Area::Tool,
            format_args!("last 24h entry\nstderr line two\nstderr line three"),
        );
        log.write_at(
            moment("2026-12-14", 13, 30),
            Area::Pending,
            format_args!("last hour entry\ncontinuation detail"),
        );

        let now = moment("2026-12-14", 14, 0);
        let summary = test_summary();
        let user = test_user();

        let last_hour = build_export_at(
            &log,
            DebugLogExportOptions {
                range: DebugLogExportRange::LastHour,
                include_summary: false,
                privacy: all_off(),
            },
            &summary,
            &user,
            now,
        );
        assert!(last_hour.contains("last hour entry"), "{last_hour}");
        assert!(last_hour.contains("continuation detail"), "{last_hour}");
        assert!(!last_hour.contains("last 24h entry"), "{last_hour}");

        let last_24h = build_export_at(
            &log,
            DebugLogExportOptions {
                range: DebugLogExportRange::Last24Hours,
                include_summary: false,
                privacy: all_off(),
            },
            &summary,
            &user,
            now,
        );
        assert!(last_24h.contains("last 24h entry"));
        assert!(last_24h.contains("stderr line three"));
        assert!(last_24h.contains("last hour entry"));
        assert!(!last_24h.contains("yesterday-ish entry"));
        assert!(!last_24h.contains("older week entry"));

        let current = build_export_at(
            &log,
            DebugLogExportOptions {
                range: DebugLogExportRange::CurrentLog,
                include_summary: false,
                privacy: all_off(),
            },
            &summary,
            &user,
            now,
        );
        assert!(current.contains("yesterday-ish entry"));
        assert!(current.contains("last hour entry"));
        assert!(!current.contains("older week entry"));

        let all = build_export_at(
            &log,
            DebugLogExportOptions {
                range: DebugLogExportRange::AllKeptLogs,
                include_summary: false,
                privacy: all_off(),
            },
            &summary,
            &user,
            now,
        );
        assert!(all.contains("older week entry"));
        assert!(all.contains("last hour entry"));
    }

    #[test]
    fn always_strips_secrets_even_when_all_privacy_toggles_are_off() {
        let raw = [
            "Authorization: Bearer super_secret_bearer_token_12345",
            "Proxy-Authorization: Basic dXNlcjpwYXNz",
            "Cookie: session=abc987def654; theme=dark",
            "X-Api-Key: secret_api_key_value",
            "yt-dlp --video-password my-pass --token cli_secret_tok https://user:pw123@example.com/dl?v=9&passkey=pk999&api_key=ak111",
            "https://tracker.example/announce/0123456789abcdef0123456789",
            "https://tracker.example/0123456789abcdef0123456789/announce",
            "magnet:?xt=urn:btih:ABCDEF&tr=https%3A%2F%2Ftracker.example%2Fannounce%2F0123456789abcdef0123456789",
            r#"{"password": "json_secret_password", "refresh_token": "rt_secret"}"#,
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U",
            "ghp_1234567890abcdefghijklmnopqrstuvwx",
            "already masked password=<password>",
        ]
        .join("\n");

        let sanitized = sanitize_log_text(&raw, all_off(), &test_user());
        for forbidden in [
            "super_secret_bearer_token_12345",
            "dXNlcjpwYXNz",
            "abc987def654",
            "secret_api_key_value",
            "my-pass",
            "cli_secret_tok",
            "pw123",
            "pk999",
            "ak111",
            "0123456789abcdef0123456789",
            "json_secret_password",
            "rt_secret",
            "dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U",
            "ghp_1234567890abcdefghijklmnopqrstuvwx",
        ] {
            assert!(
                !sanitized.contains(forbidden),
                "leaked {forbidden} in:\n{sanitized}"
            );
        }
        assert!(sanitized.contains("v=9"), "{sanitized}");
        assert!(sanitized.contains("password=<password>"), "{sanitized}");
    }

    #[test]
    fn toggles_each_privacy_redaction_independently() {
        let sample_paths = r#"Saved C:\Users\Alice\Videos\clip.mp4 and D:\Media Archive\show.mkv and \\nas\share\docs\note.txt and file:///C:/Users/Bob/test.png and {"p": "C:\\Users\\Carol\\x"}"#;
        let paths_on = sanitize_log_text(
            sample_paths,
            DebugLogPrivacyOptions {
                hide_paths: true,
                ..all_off()
            },
            &test_user(),
        );
        assert!(!paths_on.contains("Alice"), "{paths_on}");
        assert!(!paths_on.contains("Bob"), "{paths_on}");
        assert!(!paths_on.contains("Carol"), "{paths_on}");
        assert!(!paths_on.contains("Media Archive"), "{paths_on}");
        assert!(!paths_on.contains("nas\\share"), "{paths_on}");
        assert!(paths_on.contains(r"C:\Users\<user>\<path>"), "{paths_on}");
        assert!(paths_on.contains("<path>"), "{paths_on}");

        let sample_urls = "GET https://alice:pw@example.com:8443/watch/abc123?token=secret&list=xyz#t=10. Root https://site.org/ and magnet:?xt=urn:btih:12345";
        let urls_on = sanitize_log_text(
            sample_urls,
            DebugLogPrivacyOptions {
                redact_urls_to_domain: true,
                ..all_off()
            },
            &test_user(),
        );
        assert!(
            urls_on.contains("https://example.com:8443/<redacted>."),
            "{urls_on}"
        );
        assert!(!urls_on.contains("<redacted><redacted>"), "{urls_on}");
        assert!(urls_on.contains("https://site.org/"), "{urls_on}");
        assert!(urls_on.contains("magnet:?<redacted>"), "{urls_on}");
        assert!(!urls_on.contains("abc123"), "{urls_on}");
        assert!(!urls_on.contains("urn:btih:12345"), "{urls_on}");

        let sample_titles = "video on YouTube, abc \u{201c}Secret Concert\u{201d} by @RealCreator file D:\\Cool Movie.mp4 tool yt-dlp.exe settings.json";
        let titles_on = sanitize_log_text(
            sample_titles,
            DebugLogPrivacyOptions {
                hide_titles_and_creators: true,
                ..all_off()
            },
            &test_user(),
        );
        assert!(!titles_on.contains("Secret Concert"), "{titles_on}");
        assert!(!titles_on.contains("@RealCreator"), "{titles_on}");
        assert!(!titles_on.contains("Cool Movie"), "{titles_on}");
        assert!(titles_on.contains("<filename>.mp4"), "{titles_on}");
        assert!(titles_on.contains("yt-dlp.exe"), "{titles_on}");
        assert!(titles_on.contains("settings.json"), "{titles_on}");

        let sample_profiles = r#"yt-dlp --cookies-from-browser zen:ab12cd.default-release::PersonalProbe | Probe Zen (ab12cd.default-release): ok | Cookies for x.com: Firefox (Work) | profile "Main" container "Shopping" firefox-container-7 \Profiles\xyz.default\cookies.sqlite"#;
        let profiles_on = sanitize_log_text(
            sample_profiles,
            DebugLogPrivacyOptions {
                hide_browser_profiles: true,
                ..all_off()
            },
            &test_user(),
        );
        assert!(!profiles_on.contains("ab12cd"), "{profiles_on}");
        assert!(!profiles_on.contains("PersonalProbe"), "{profiles_on}");
        assert!(!profiles_on.contains("(Work)"), "{profiles_on}");
        assert!(!profiles_on.contains("Shopping"), "{profiles_on}");
        assert!(
            !profiles_on.contains("firefox-container-7"),
            "{profiles_on}"
        );
        assert!(!profiles_on.contains("xyz.default"), "{profiles_on}");
        assert!(
            profiles_on.contains("zen:<profile>::<container>"),
            "{profiles_on}"
        );

        let sample_ips = "2026-12-14 14:03:22.005  Tool      Connected 192.168.1.42:8080 and 2001:db8::1 and [fe80::1]:51413 via socks5://alice:pw@proxy.secret.net:1080 --proxy http://my.proxy.local:8888 Tsundoku 0.2.228 build 10.0.26100.4061 libtorrent 2.0.11";
        let ips_on = sanitize_log_text(
            sample_ips,
            DebugLogPrivacyOptions {
                redact_ips_and_proxies: true,
                ..all_off()
            },
            &test_user(),
        );
        assert!(
            ips_on.contains("14:03:22.005"),
            "timestamp must stay: {ips_on}"
        );
        assert!(!ips_on.contains("192.168.1.42"), "{ips_on}");
        assert!(!ips_on.contains("2001:db8::1"), "{ips_on}");
        assert!(!ips_on.contains("fe80::1"), "{ips_on}");
        assert!(!ips_on.contains("proxy.secret.net"), "{ips_on}");
        assert!(!ips_on.contains("my.proxy.local"), "{ips_on}");
        assert!(ips_on.contains("socks5://<proxy>"), "{ips_on}");
        assert!(ips_on.contains("--proxy <proxy>"), "{ips_on}");
        assert!(ips_on.contains("0.2.228"), "{ips_on}");
        assert!(ips_on.contains("10.0.26100.4061"), "{ips_on}");
        assert!(ips_on.contains("libtorrent 2.0.11"), "{ips_on}");
    }

    #[test]
    fn includes_non_sensitive_summary_and_truncates_large_previews() {
        let dir = tempfile::tempdir().unwrap();
        let log = DebugLog::new(
            dir.path().join("debug"),
            DebugLogSettings {
                mode: DebugLogMode::On,
                began: Some("2026-12-14".to_owned()),
                verbose: true,
            },
        );
        let now = moment("2026-12-14", 15, 0);
        for idx in 0..750 {
            log.write_at(
                moment("2026-12-14", 14, idx % 60),
                Area::Downloads,
                format_args!("line #{idx}"),
            );
        }
        let preview = preview_export_at(
            &log,
            DebugLogExportOptions {
                range: DebugLogExportRange::CurrentLog,
                include_summary: true,
                privacy: DebugLogPrivacyOptions::default(),
            },
            &test_summary(),
            &test_user(),
            now,
        );
        assert!(preview.truncated);
        assert_eq!(preview.matched_entries, 750);
        assert!(preview.total_lines > 750);
        assert!(
            preview
                .preview_text
                .contains("Tsundoku 0.2.228 (installed)")
        );
        assert!(preview.preview_text.contains("Cookies Mode: Automatic"));
        assert!(!preview.preview_text.contains("Alice"));
        assert!(preview.total_bytes as usize > preview.preview_text.len());
        assert_eq!(preview.suggested_name, "tsundoku-debug-log-2026-12-14");
    }

    #[test]
    fn writes_log_and_deflate_zip_exports() {
        let dir = tempfile::tempdir().unwrap();
        let content = line(
            moment("2026-12-14", 14, 0),
            Area::App,
            format_args!("first\nsecond"),
        ) + INDENT
            + "extra";

        let log_path = dir.path().join("export.log");
        write_export_file(&log_path, &content, DebugLogExportFormat::Log, "export.log").unwrap();
        assert_eq!(fs::read_to_string(&log_path).unwrap(), content);

        let zip_path = dir.path().join("export.zip");
        write_export_file(&zip_path, &content, DebugLogExportFormat::Zip, "export.log").unwrap();
        let mut archive = ZipArchive::new(File::open(&zip_path).unwrap()).unwrap();
        assert_eq!(archive.len(), 1);
        let mut entry = archive.by_name("export.log").unwrap();
        assert_eq!(entry.compression(), CompressionMethod::Deflated);
        let mut extracted = String::new();
        entry.read_to_string(&mut extracted).unwrap();
        assert_eq!(extracted, content);
    }
}
