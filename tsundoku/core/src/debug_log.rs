//! The debug log (Settings → About → Debug Log), off unless the person turns it on: what happens to each link and
//! download, a line each with the time, so a link that failed among many can be found and its reason read. Every part
//! of the app writes to it through `write`: the links added and where from, each read and its answer (`pending`,
//! `preview`), what Pending did with each link, downloads starting and ending (`downloads`), every program run
//! (`process`) and Tsundoku's own web requests (`hosts`, `downloads::file_runner`, `tools`). Passwords are never
//! written: a tool's arguments go through `passwords::hidden_in_arguments`, and nothing else is given one.
//!
//! A log covers the 7 days from the day it began and is named after them ("Debug Log 2026-12-06 to 2026-12-12.log",
//! in `logs\debug`). On writes one, then stops by itself as if turned off. Advanced never stops: once a log's 7 days
//! are over, the next one begins. Beginning a log deletes all but it and the one before it, so Advanced always keeps
//! the last 7 to 14 days.

use std::fmt::{self, Write as _};
use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub mod export;
pub use export::{
    DebugLogExportFormat, DebugLogExportOptions, DebugLogExportPreview, DebugLogExportRange,
    DebugLogPrivacyOptions, DebugLogSummaryContext,
};

use crate::bug_report::UserNames;
use crate::local_time::{self, Day, LocalMoment};
use crate::metadata::VideoInfo;
use crate::settings::{SettingsError, SettingsStore};
use crate::sync::lock;

/// How many days one log covers.
const DAYS_PER_LOG: i64 = 7;
const NAME_START: &str = "Debug Log ";
const NAME_END: &str = ".log";
/// What a line's text starts after, so the lines after the first of a message line up with it: the time, two
/// spaces, the area and a space.
const INDENT: &str = "                                   ";

/// Whether the debug log is written. Settings → About → Debug Log picks it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DebugLogMode {
    #[default]
    Off,
    /// One log, for 7 days, then off.
    On,
    /// Always, a log every 7 days, keeping the one before.
    Advanced,
}

/// The debug log's part of `settings.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DebugLogSettings {
    pub mode: DebugLogMode,
    /// The day the first log began, as YYYY-MM-DD in local time: On's only log, and the day Advanced's logs are
    /// counted from, 7 days each. Kept when it's turned off.
    pub began: Option<String>,
    /// Whether detailed diagnostic traces and slow-IPC timings are written when logging is active (`TSUN-119`).
    pub verbose: bool,
}

/// What Settings shows of the debug log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DebugLogStatus {
    /// Off once On's 7 days are over, whatever `settings.json` still says.
    pub mode: DebugLogMode,
    /// The first and last days of the log being written, as YYYY-MM-DD; none while it's off. On stops after the last.
    pub first_day: Option<String>,
    pub last_day: Option<String>,
    /// Whether there's a log to open, written now or before.
    pub has_log: bool,
    /// Whether detailed diagnostic traces and slow-IPC timings are written while logging is active.
    pub verbose: bool,
}

/// Which part of the app a line is about, written at its start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    /// Tsundoku starting, and the debug log itself.
    App,
    /// Links arriving from outside the window: the clipboard watcher, the clipboard shortcut, a browser, Click'n'Load
    /// buttons, dropped files.
    Adding,
    Pending,
    /// Torrents: magnet links and .torrent files added, and their file lists read.
    Torrents,
    /// The preview card.
    Preview,
    Downloads,
    Watched,
    /// A program run: yt-dlp, gallery-dl, ffmpeg, Deno.
    Tool,
    /// A web request Tsundoku makes itself.
    Web,
    /// A page read in one of Tsundoku's hidden windows (Patreon, Fanbox, Pixiv's messages).
    Window,
    /// The browser's downloads, offered by Tsundoku's browser extension: the site, the status and the verdict only.
    Browser,
    /// Frontend UI errors and slow IPC timing diagnostics (`TSUN-119`).
    Ui,
}

impl Area {
    fn name(self) -> &'static str {
        match self {
            Self::App => "App",
            Self::Adding => "Adding",
            Self::Pending => "Pending",
            Self::Torrents => "Torrents",
            Self::Preview => "Preview",
            Self::Downloads => "Downloads",
            Self::Watched => "Watched",
            Self::Tool => "Tool",
            Self::Web => "Web",
            Self::Window => "Window",
            Self::Browser => "Browser",
            Self::Ui => "UI",
        }
    }
}

/// The debug log: its folder, its choice, and the log written now.
pub struct DebugLog {
    folder: PathBuf,
    /// Whether lines are written: a quick look for `write`, which every part of the app calls.
    writing: AtomicBool,
    /// Whether detailed verbose traces are enabled (`writing && settings.verbose`).
    verbose: AtomicBool,
    state: Mutex<State>,
}

struct State {
    settings: DebugLogSettings,
    open: Option<OpenLog>,
}

/// The log lines go to now: its first day, and the file, opened to add to.
struct OpenLog {
    first_day: Day,
    file: File,
}

/// The debug log every part of the app writes to, once the app has started it.
static ACTIVE: OnceLock<Arc<DebugLog>> = OnceLock::new();

impl DebugLog {
    /// The debug log in `folder` (`logs\debug`), as `settings` says.
    pub fn new(folder: PathBuf, settings: DebugLogSettings) -> Self {
        let writing = log_start(&settings, local_time::now().day).is_some();
        let verbose = writing && settings.verbose;
        Self {
            folder,
            writing: AtomicBool::new(writing),
            verbose: AtomicBool::new(verbose),
            state: Mutex::new(State {
                settings,
                open: None,
            }),
        }
    }

    /// The folder its logs are in.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// What Settings shows.
    pub fn status(&self) -> DebugLogStatus {
        self.status_on(local_time::now().day)
    }

    fn status_on(&self, today: Day) -> DebugLogStatus {
        let settings = lock(&self.state).settings.clone();
        let first_day = log_start(&settings, today);
        DebugLogStatus {
            mode: first_day.map_or(DebugLogMode::Off, |_| settings.mode),
            first_day: first_day.map(|day| day.to_string()),
            last_day: first_day.map(|day| last_day(day).to_string()),
            has_log: self.latest().is_some(),
            verbose: settings.verbose,
        }
    }

    /// The newest log, written now or before, for Open Log and Show in Folder.
    pub fn latest(&self) -> Option<PathBuf> {
        logs_in(&self.folder)
            .into_iter()
            .max_by_key(|(first_day, _)| *first_day)
            .map(|(_, path)| path)
    }

    /// All kept logs in chronological order (oldest first, newest last).
    pub fn all_logs(&self) -> Vec<PathBuf> {
        let mut logs = logs_in(&self.folder);
        logs.sort_by_key(|(first_day, _)| *first_day);
        logs.into_iter().map(|(_, path)| path).collect()
    }

    /// Builds the full sanitized debug log export string according to `options`.
    pub fn build_export(
        &self,
        options: DebugLogExportOptions,
        summary: &DebugLogSummaryContext,
        user: &UserNames,
    ) -> String {
        export::build_export_at(self, options, summary, user, local_time::now())
    }

    /// Builds the live preview payload (truncated for display if massive) with exact full totals.
    pub fn preview_export(
        &self,
        options: DebugLogExportOptions,
        summary: &DebugLogSummaryContext,
        user: &UserNames,
    ) -> DebugLogExportPreview {
        export::preview_export_at(self, options, summary, user, local_time::now())
    }

    /// Turns the debug log off, on or to Advanced, saved in `settings`. On and Advanced go on with the log being
    /// written, if there's one; otherwise a log begins today.
    pub fn set_mode(
        &self,
        mode: DebugLogMode,
        settings: &SettingsStore,
    ) -> Result<DebugLogStatus, SettingsError> {
        let now = local_time::now();
        let next = next_settings(&lock(&self.state).settings, mode, now.day);
        if mode == DebugLogMode::Off {
            self.write_at(now, Area::App, format_args!("Debug log turned off"));
        }
        settings.update(|all| all.debug_log = next.clone())?;
        let first_day = log_start(&next, now.day);
        let is_writing = first_day.is_some();
        let is_verbose = is_writing && next.verbose;
        lock(&self.state).settings = next;
        self.writing.store(is_writing, Ordering::Relaxed);
        self.verbose.store(is_verbose, Ordering::Relaxed);
        if let Some(first_day) = first_day {
            let mode = match mode {
                DebugLogMode::On => "On, until the log's last day",
                _ => "Advanced, a new log every 7 days",
            };
            self.write_at(
                now,
                Area::App,
                format_args!(
                    "Debug log set to {mode}{} (this log: {first_day} to {})",
                    if is_verbose { " (verbose)" } else { "" },
                    last_day(first_day)
                ),
            );
        }
        Ok(self.status_on(now.day))
    }

    /// Enables or disables detailed verbose logging without changing retention mode or start date.
    pub fn set_verbose(
        &self,
        verbose: bool,
        settings: &SettingsStore,
    ) -> Result<DebugLogStatus, SettingsError> {
        let now = local_time::now();
        let mut next = lock(&self.state).settings.clone();
        next.verbose = verbose;
        settings.update(|all| all.debug_log = next.clone())?;
        let is_writing = log_start(&next, now.day).is_some();
        lock(&self.state).settings = next;
        self.writing.store(is_writing, Ordering::Relaxed);
        self.verbose.store(is_writing && verbose, Ordering::Relaxed);
        if is_writing {
            self.write_at(
                now,
                Area::App,
                format_args!(
                    "Debug log verbose tracing turned {}",
                    if verbose { "on" } else { "off" }
                ),
            );
        }
        Ok(self.status_on(now.day))
    }

    /// Adds a line to the log being written: the time, `area` and `message`, its lines after the first indented. A
    /// log whose 7 days are over makes way for the next one, or with On, stops the log.
    fn write_at(&self, moment: LocalMoment, area: Area, message: fmt::Arguments<'_>) {
        let mut state = lock(&self.state);
        let Some(first_day) = log_start(&state.settings, moment.day) else {
            // On's 7 days are over: nothing more is written until it's turned on again.
            state.open = None;
            self.writing.store(false, Ordering::Relaxed);
            self.verbose.store(false, Ordering::Relaxed);
            return;
        };
        if state
            .open
            .as_ref()
            .is_none_or(|open| open.first_day != first_day)
        {
            state.open = self.open_log(first_day);
        }
        if let Some(open) = &mut state.open {
            // A line that can't be written is lost: the log never stops the app.
            let _ = open.file.write_all(line(moment, area, message).as_bytes());
        }
    }

    /// Opens the log beginning on `first_day` to add to, making it if needed, and deletes the logs before the one
    /// before it.
    fn open_log(&self, first_day: Day) -> Option<OpenLog> {
        fs::create_dir_all(&self.folder).ok()?;
        let path = self.folder.join(log_name(first_day));
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .ok()?;
        delete_older_logs(&self.folder, first_day);
        Some(OpenLog { first_day, file })
    }
}

/// Makes `log` the debug log every part of the app writes to. Only the first call counts.
pub fn start(log: Arc<DebugLog>) {
    let _ = ACTIVE.set(log);
}

/// Whether lines are written now, for a part of the app to skip gathering what only a line would need.
pub fn writing() -> bool {
    ACTIVE
        .get()
        .is_some_and(|log| log.writing.load(Ordering::Relaxed))
}

/// Whether detailed verbose tracing is active (`writing() && settings.verbose`).
pub fn verbose() -> bool {
    ACTIVE
        .get()
        .is_some_and(|log| log.verbose.load(Ordering::Relaxed))
}

/// Writes a line in the debug log, when it's on: `message` is only put together then. Its lines after the first are
/// indented under it.
pub fn write(area: Area, message: fmt::Arguments<'_>) {
    if let Some(log) = ACTIVE.get()
        && log.writing.load(Ordering::Relaxed)
    {
        log.write_at(local_time::now(), area, message);
    }
}

/// Writes a detailed diagnostic trace line only when debug logging is active AND `verbose` is enabled.
pub fn write_verbose(area: Area, message: fmt::Arguments<'_>) {
    if let Some(log) = ACTIVE.get()
        && log.verbose.load(Ordering::Relaxed)
    {
        log.write_at(local_time::now(), area, message);
    }
}

/// Formats an elapsed duration consistently (`240 ms` below 1 s, `3.4 s` at or above 1 s).
pub fn format_elapsed(elapsed: Duration) -> String {
    let ms = elapsed.as_millis();
    if ms < 1000 {
        format!("{ms} ms")
    } else {
        format!("{:.1} s", elapsed.as_secs_f64())
    }
}

fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let value = bytes as f64;
    if value >= GB {
        format!("{:.1} GB", value / GB)
    } else if value >= MB {
        format!("{:.1} MB", value / MB)
    } else if value >= KB {
        format!("{:.1} KB", value / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Formats transferred bytes, duration, and average speed when duration is non-trivial (`52.4 MB in 3.2 s (16.4 MB/s)`).
pub fn format_bytes_rate(bytes: u64, elapsed: Duration) -> String {
    let total = format_size(bytes);
    let duration = format_elapsed(elapsed);
    let secs = elapsed.as_secs_f64();
    if bytes > 0 && secs >= 0.05 {
        let rate = format_size((bytes as f64 / secs).round() as u64);
        format!("{total} in {duration} ({rate}/s)")
    } else if bytes > 0 {
        format!("{total} in {duration}")
    } else {
        format!("in {duration}")
    }
}

const SENSITIVE_QUERY_KEYS: &[&str] = &[
    "token",
    "passkey",
    "key",
    "apikey",
    "api_key",
    "auth",
    "sig",
    "signature",
    "cookie",
    "cookies",
    "password",
    "secret",
    "access_token",
    "session",
    "sid",
    "phpsessid",
];

fn is_sensitive_param(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    SENSITIVE_QUERY_KEYS.contains(&lower.as_str())
}

/// Redacts embedded credentials (`user:pass@`) and sensitive query values (tokens, passkeys, auth) in URLs.
pub fn redact_url(raw: &str) -> String {
    let Ok(mut parsed) = reqwest::Url::parse(raw) else {
        return raw.to_owned();
    };
    let has_user = !parsed.username().is_empty();
    let has_password = parsed.password().is_some();
    if has_user {
        let _ = parsed.set_username("REDACTED");
    }
    if has_password {
        let _ = parsed.set_password(Some("REDACTED"));
    }
    if parsed.query().is_some() {
        let pairs: Vec<(String, String)> = parsed
            .query_pairs()
            .map(|(key, value)| {
                if is_sensitive_param(&key) {
                    (key.into_owned(), "REDACTED".to_owned())
                } else {
                    (key.into_owned(), value.into_owned())
                }
            })
            .collect();
        if !pairs.is_empty() {
            let mut serializer = parsed.query_pairs_mut();
            serializer.clear();
            for (key, value) in &pairs {
                serializer.append_pair(key, value);
            }
        }
    }
    parsed.to_string()
}

const MAX_UI_LOG_CHARS: usize = 2000;

/// Sanitizes an arbitrary UI error or IPC summary string for `Area::Ui`: redacts sensitive URL tokens and caps length.
pub fn sanitize_ui_message(raw: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len().min(MAX_UI_LOG_CHARS));
    for word in raw.split_inclusive(char::is_whitespace) {
        let trimmed = word.trim_end();
        let trailing = &word[trimmed.len()..];
        let stripped = trimmed.trim_end_matches([',', '.', ')', ']', '"', '\'']);
        let suffix = &trimmed[stripped.len()..];
        if stripped.starts_with("http://") || stripped.starts_with("https://") {
            cleaned.push_str(&redact_url(stripped));
            cleaned.push_str(suffix);
        } else {
            cleaned.push_str(trimmed);
        }
        cleaned.push_str(trailing);
        if cleaned.chars().count() >= MAX_UI_LOG_CHARS {
            break;
        }
    }
    if cleaned.chars().count() > MAX_UI_LOG_CHARS {
        let mut end = MAX_UI_LOG_CHARS;
        while !cleaned.is_char_boundary(end) {
            end -= 1;
        }
        cleaned.truncate(end);
        cleaned.push('…');
    }
    cleaned
}

/// Sends a web request Tsundoku makes itself and gives its answer, writing both in the debug log while it's on: the
/// method and address, then the status (and where a redirect led) or why it failed, with how long it took to answer.
/// What a request sends (its headers and body, where a sign-in or a password goes) is never written.
pub fn send(
    request: reqwest::blocking::RequestBuilder,
) -> reqwest::Result<reqwest::blocking::Response> {
    if !writing() {
        return request.send();
    }
    let (client, request) = request.build_split();
    let request = request?;
    let (method, url) = (request.method().clone(), request.url().clone());
    let started = Instant::now();
    let answer = client.execute(request);
    let seconds = started.elapsed().as_secs_f64();
    match &answer {
        Ok(response) => {
            let landed = if *response.url() == url {
                String::new()
            } else {
                format!(" at {}", response.url())
            };
            write(
                Area::Web,
                format_args!(
                    "{method} {url}: {}{landed} after {seconds:.1} s",
                    response.status()
                ),
            );
        }
        Err(error) => write(
            Area::Web,
            format_args!("{method} {url}: failed after {seconds:.1} s: {error}"),
        ),
    }
    answer
}

/// What a link was read as, for a line: what it is, its site, its ID there and its title.
pub fn described_video(video: &VideoInfo) -> String {
    let kind = if video.files.is_some() {
        "shared files"
    } else if video.post.is_some() {
        "post"
    } else {
        "video"
    };
    format!(
        "{kind} on {}, {} \u{201c}{}\u{201d}",
        video.site_name, video.video_id, video.title
    )
}

/// A value as a line shows it: its JSON, as the UI gets it (an error with its kind and detail).
pub fn described(value: &impl Serialize) -> String {
    serde_json::to_string(value).unwrap_or_else(|error| format!("(unreadable: {error})"))
}

/// The first day of the log written on `today`: On's only log, from the day it began, for its 7 days; Advanced's log
/// of the 7 days `today` falls in, counted from that day. `None` when nothing is written. A clock set back before the
/// first log writes in it.
fn log_start(settings: &DebugLogSettings, today: Day) -> Option<Day> {
    let began = settings.began.as_deref().and_then(Day::parse)?;
    let since = today.since(began).max(0);
    match settings.mode {
        DebugLogMode::Off => None,
        DebugLogMode::On => (since < DAYS_PER_LOG).then_some(began),
        DebugLogMode::Advanced => Some(began.plus(since / DAYS_PER_LOG * DAYS_PER_LOG)),
    }
}

/// The choice saved when `mode` is picked: On and Advanced go on with the log being written, so switching between them
/// keeps its days, and otherwise begin one today. Off keeps the day, which then means nothing.
fn next_settings(current: &DebugLogSettings, mode: DebugLogMode, today: Day) -> DebugLogSettings {
    let began = match mode {
        DebugLogMode::Off => current.began.clone(),
        DebugLogMode::On | DebugLogMode::Advanced => {
            Some(log_start(current, today).unwrap_or(today).to_string())
        }
    };
    DebugLogSettings {
        mode,
        began,
        verbose: current.verbose,
    }
}

fn last_day(first_day: Day) -> Day {
    first_day.plus(DAYS_PER_LOG - 1)
}

/// A log's file name: "Debug Log 2026-12-06 to 2026-12-12.log".
fn log_name(first_day: Day) -> String {
    format!(
        "{NAME_START}{first_day} to {}{NAME_END}",
        last_day(first_day)
    )
}

/// The first day of the log a file name is, or `None` for another file.
fn first_day_of(name: &str) -> Option<Day> {
    let days = name.strip_prefix(NAME_START)?.strip_suffix(NAME_END)?;
    let (first, _) = days.split_once(" to ")?;
    Day::parse(first)
}

/// The logs in `folder`, each with its first day.
fn logs_in(folder: &Path) -> Vec<(Day, PathBuf)> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let first_day = first_day_of(&entry.file_name().to_string_lossy())?;
            Some((first_day, entry.path()))
        })
        .collect()
}

/// Deletes the logs that began before the one before `current`'s. A log after it (a clock set back) is left.
fn delete_older_logs(folder: &Path, current: Day) {
    let logs = logs_in(folder);
    let previous = logs
        .iter()
        .map(|(first_day, _)| *first_day)
        .filter(|first_day| *first_day < current)
        .max();
    for (first_day, path) in logs {
        if first_day < current && Some(first_day) != previous {
            let _ = fs::remove_file(path);
        }
    }
}

/// A line of the log: "2026-12-06 14:03:22.123  Pending   message", the message's lines after the first indented.
fn line(moment: LocalMoment, area: Area, message: fmt::Arguments<'_>) -> String {
    let message = message.to_string();
    let mut lines = message.lines();
    let mut text = format!(
        "{moment}  {:<9} {}\n",
        area.name(),
        lines.next().unwrap_or_default()
    );
    for more in lines {
        let _ = writeln!(text, "{INDENT}{more}");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Day {
        Day::parse(text).unwrap()
    }

    fn moment(text: &str) -> LocalMoment {
        LocalMoment {
            day: day(text),
            milliseconds: ((14 * 60 + 3) * 60 + 22) * 1000 + 5,
        }
    }

    fn settings(mode: DebugLogMode, began: &str) -> DebugLogSettings {
        DebugLogSettings {
            mode,
            began: Some(began.to_owned()),
            verbose: false,
        }
    }

    fn log_in(folder: &Path, settings: DebugLogSettings) -> DebugLog {
        DebugLog::new(folder.join("debug"), settings)
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    #[test]
    fn on_writes_one_log_for_seven_days_then_stops() {
        let on = settings(DebugLogMode::On, "2026-12-06");
        assert_eq!(log_start(&on, day("2026-12-06")), Some(day("2026-12-06")));
        assert_eq!(log_start(&on, day("2026-12-12")), Some(day("2026-12-06")));
        assert_eq!(log_start(&on, day("2026-12-13")), None);
        // A clock set back writes in the first log.
        assert_eq!(log_start(&on, day("2026-12-01")), Some(day("2026-12-06")));
        let off = settings(DebugLogMode::Off, "2026-12-06");
        assert_eq!(log_start(&off, day("2026-12-06")), None);
        assert_eq!(
            log_start(&DebugLogSettings::default(), day("2026-12-06")),
            None
        );
    }

    #[test]
    fn advanced_begins_a_log_every_seven_days_from_the_first() {
        let advanced = settings(DebugLogMode::Advanced, "2026-12-06");
        assert_eq!(
            log_start(&advanced, day("2026-12-12")),
            Some(day("2026-12-06"))
        );
        assert_eq!(
            log_start(&advanced, day("2026-12-13")),
            Some(day("2026-12-13"))
        );
        assert_eq!(
            log_start(&advanced, day("2026-12-19")),
            Some(day("2026-12-13"))
        );
        // After weeks without Tsundoku running, the log of the 7 days today falls in.
        assert_eq!(
            log_start(&advanced, day("2027-01-05")),
            Some(day("2027-01-03"))
        );
    }

    #[test]
    fn picking_on_or_advanced_goes_on_with_the_log_being_written() {
        let today = day("2026-12-09");
        let off = DebugLogSettings::default();
        assert_eq!(
            next_settings(&off, DebugLogMode::On, today),
            settings(DebugLogMode::On, "2026-12-09")
        );
        let advanced = settings(DebugLogMode::Advanced, "2026-11-29");
        // Advanced's log of 6 to 12 December goes on, and On stops after it.
        assert_eq!(
            next_settings(&advanced, DebugLogMode::On, today),
            settings(DebugLogMode::On, "2026-12-06")
        );
        let on = settings(DebugLogMode::On, "2026-12-06");
        assert_eq!(
            next_settings(&on, DebugLogMode::Advanced, today),
            settings(DebugLogMode::Advanced, "2026-12-06")
        );
        // On's log is over: picking On again begins another.
        assert_eq!(
            next_settings(&on, DebugLogMode::On, day("2026-12-20")),
            settings(DebugLogMode::On, "2026-12-20")
        );
        assert_eq!(
            next_settings(&on, DebugLogMode::Off, today),
            settings(DebugLogMode::Off, "2026-12-06")
        );
    }

    #[test]
    fn names_a_log_after_its_days_and_reads_them_back() {
        assert_eq!(
            log_name(day("2026-12-27")),
            "Debug Log 2026-12-27 to 2027-01-02.log"
        );
        assert_eq!(
            first_day_of("Debug Log 2026-12-27 to 2027-01-02.log"),
            Some(day("2026-12-27"))
        );
        for other in [
            "1.log",
            "Debug Log.log",
            "Debug Log 2026-12-27.txt",
            "notes.txt",
        ] {
            assert_eq!(first_day_of(other), None, "{other}");
        }
    }

    #[test]
    fn writes_lines_with_the_time_and_area_and_indents_the_rest() {
        let text = line(
            moment("2026-12-06"),
            Area::Tool,
            format_args!("yt-dlp ended with code 1\nERROR: [generic] Unsupported URL"),
        );
        assert_eq!(
            text,
            "2026-12-06 14:03:22.005  Tool      yt-dlp ended with code 1\n\
             \x20                                  ERROR: [generic] Unsupported URL\n"
        );
        assert_eq!(INDENT.len(), "2026-12-06 14:03:22.005  Downloads ".len());
    }

    #[test]
    fn advanced_keeps_the_log_before_and_deletes_older_ones() {
        let folder = tempfile::tempdir().unwrap();
        let log = log_in(
            folder.path(),
            settings(DebugLogMode::Advanced, "2026-11-22"),
        );
        let logs = folder.path().join("debug");
        fs::create_dir_all(&logs).unwrap();
        fs::write(logs.join("notes.txt"), "mine").unwrap();
        for at in ["2026-11-22", "2026-11-29", "2026-12-06", "2026-12-13"] {
            log.write_at(moment(at), Area::Pending, format_args!("read on {at}"));
        }
        assert_eq!(
            names(&logs),
            [
                "Debug Log 2026-12-06 to 2026-12-12.log",
                "Debug Log 2026-12-13 to 2026-12-19.log",
                "notes.txt",
            ]
        );
        let current =
            fs::read_to_string(logs.join("Debug Log 2026-12-13 to 2026-12-19.log")).unwrap();
        assert_eq!(
            current,
            "2026-12-13 14:03:22.005  Pending   read on 2026-12-13\n"
        );
        assert_eq!(
            log.latest(),
            Some(logs.join("Debug Log 2026-12-13 to 2026-12-19.log"))
        );
    }

    #[test]
    fn on_stops_writing_once_its_seven_days_are_over() {
        let folder = tempfile::tempdir().unwrap();
        let log = log_in(folder.path(), settings(DebugLogMode::On, "2026-12-06"));
        log.write_at(moment("2026-12-12"), Area::App, format_args!("last day"));
        log.write_at(moment("2026-12-13"), Area::App, format_args!("too late"));
        assert!(!log.writing.load(Ordering::Relaxed));
        let logs = folder.path().join("debug");
        assert_eq!(names(&logs), ["Debug Log 2026-12-06 to 2026-12-12.log"]);
        let text = fs::read_to_string(logs.join("Debug Log 2026-12-06 to 2026-12-12.log")).unwrap();
        assert!(
            text.contains("last day") && !text.contains("too late"),
            "{text}"
        );
        let status = log.status_on(day("2026-12-13"));
        assert_eq!(status.mode, DebugLogMode::Off);
        assert_eq!(status.first_day, None);
        assert!(status.has_log);
    }

    #[test]
    fn set_mode_saves_the_choice_and_says_so_in_the_log() {
        let folder = tempfile::tempdir().unwrap();
        let store = SettingsStore::open(folder.path().join("settings.json")).unwrap();
        let log = log_in(folder.path(), DebugLogSettings::default());
        assert!(!log.writing.load(Ordering::Relaxed));
        assert!(!log.status().has_log);

        let status = log.set_mode(DebugLogMode::On, &store).unwrap();
        let today = local_time::now().day;
        assert_eq!(status.mode, DebugLogMode::On);
        assert_eq!(status.first_day, Some(today.to_string()));
        assert_eq!(status.last_day, Some(today.plus(6).to_string()));
        assert!(status.has_log, "turning it on writes its first line");
        assert_eq!(
            store.get().debug_log,
            settings(DebugLogMode::On, &today.to_string())
        );
        assert!(log.writing.load(Ordering::Relaxed));

        let status = log.set_mode(DebugLogMode::Off, &store).unwrap();
        assert_eq!(status.mode, DebugLogMode::Off);
        assert!(!log.writing.load(Ordering::Relaxed));
        assert_eq!(store.get().debug_log.mode, DebugLogMode::Off);
        let text = fs::read_to_string(log.latest().unwrap()).unwrap();
        assert!(text.contains("Debug log set to On"), "{text}");
        assert!(text.contains("Debug log turned off"), "{text}");
    }

    #[test]
    fn verbose_setting_gates_and_persists_separately_from_mode() {
        let folder = tempfile::tempdir().unwrap();
        let store = SettingsStore::open(folder.path().join("settings.json")).unwrap();
        let log = log_in(folder.path(), DebugLogSettings::default());
        assert!(!log.writing.load(Ordering::Relaxed));
        assert!(!log.verbose.load(Ordering::Relaxed));

        // Toggling verbose while Off persists the preference without activating writes.
        let status = log.set_verbose(true, &store).unwrap();
        assert_eq!(status.mode, DebugLogMode::Off);
        assert!(status.verbose);
        assert!(!log.writing.load(Ordering::Relaxed));
        assert!(!log.verbose.load(Ordering::Relaxed));

        // Switching to On activates both writing and verbose.
        let status = log.set_mode(DebugLogMode::On, &store).unwrap();
        assert_eq!(status.mode, DebugLogMode::On);
        assert!(status.verbose);
        assert!(log.writing.load(Ordering::Relaxed));
        assert!(log.verbose.load(Ordering::Relaxed));

        // Toggling verbose off leaves mode On intact and writes the toggle line.
        let status = log.set_verbose(false, &store).unwrap();
        assert_eq!(status.mode, DebugLogMode::On);
        assert!(!status.verbose);
        assert!(log.writing.load(Ordering::Relaxed));
        assert!(!log.verbose.load(Ordering::Relaxed));
        let text = fs::read_to_string(log.latest().unwrap()).unwrap();
        assert!(text.contains("verbose tracing turned off"), "{text}");
    }

    #[test]
    fn formats_durations_rates_ui_area_and_redacts_secrets() {
        assert_eq!(format_elapsed(Duration::from_millis(245)), "245 ms");
        assert_eq!(format_elapsed(Duration::from_millis(1250)), "1.2 s");
        assert!(format_bytes_rate(52_428_800, Duration::from_secs(2)).contains("/s"));

        let ui_line = line(moment("2026-12-19"), Area::Ui, format_args!("Slow IPC"));
        assert_eq!(ui_line, "2026-12-19 14:03:22.005  UI        Slow IPC\n");
        assert_eq!(INDENT.len(), "2026-12-19 14:03:22.005  UI        ".len());

        let redacted =
            redact_url("https://alice:hunter2@example.com/dl?v=12&token=secret123&passkey=abc");
        assert!(!redacted.contains("alice"));
        assert!(!redacted.contains("hunter2"));
        assert!(!redacted.contains("secret123"));
        assert!(!redacted.contains("=abc"));
        assert!(redacted.contains("v=12"), "{redacted}");

        let sanitized =
            sanitize_ui_message("Fetch failed at https://tracker.org/announce?passkey=topsecret.");
        assert!(!sanitized.contains("topsecret"), "{sanitized}");
    }
}
