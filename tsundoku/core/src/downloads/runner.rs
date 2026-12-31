//! Running one download: yt-dlp with the preset's arguments for a video, gallery-dl for a post of images
//! (`post_runner`), its progress read as it goes and its output kept in the item's log. A trait, so the queue's
//! tests can use a runner that doesn't download.

use std::ffi::OsString;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;

use std::sync::Arc;

use super::direct_runner::{self, BrowserCookies, DirectJob};
use super::unpacking::{self, DownloadedFiles, UnpackJob};
use super::{DownloadError, DownloadProgress, DownloadStage, file_runner, post_runner, progress};
use crate::browser::SentHeader;
use crate::browsers::CookieSource;
use crate::cancel::CancelToken;
use crate::hosts::check::BrowserCheck;
use crate::metadata::{FileContents, PreviewError, classify_failure};
use crate::passwords::{self, Password};
use crate::presets::{Preset, PresetError};
use crate::process::{self, OutputLine, ProgramCommand, RunError, RunEvent};
use crate::room::SystemDisks;
use crate::settings::PauseRange;
use crate::tools::{ToolCacheFolder, ToolError, start_error};

/// The most recent lines of a tool's error output kept to explain a failure.
pub(super) const KEPT_ERROR_LINES: usize = 50;

/// Suffix appended to all in-flight and paused partial files inside Tsundoku's per-download temp folders so
/// recursive folder watchers never mistake incomplete media or archives for finished files.
pub(super) const PART_SUFFIX: &str = ".tsundoku.part";

/// Returns the `.tsundoku.part` path inside `temp_folder` for `stem`.
pub(super) fn part_path(temp_folder: &Path, stem: &str) -> PathBuf {
    temp_folder.join(format!("{stem}{PART_SUFFIX}"))
}

/// Migrates a pre-upgrade `.part` file into its new `.tsundoku.part` path before resuming, if present.
pub(super) fn migrate_legacy_part(legacy: &Path, current: &Path) {
    if !current.exists() && legacy.is_file() {
        let _ = fs::rename(legacy, current);
    }
}

/// Strips `.tsundoku.part` (case-insensitive) from a filename when present.
pub(super) fn strip_part_suffix(name: &str) -> &str {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(PART_SUFFIX) {
        &name[..name.len() - PART_SUFFIX.len()]
    } else {
        name
    }
}

/// Shields every file inside `dir` (recursively) that does not already end in `.tsundoku.part` by appending
/// `.tsundoku.part` so paused or failed downloads never leave final media extensions on disk.
pub(super) fn shield_temp_files(dir: &Path) {
    rewrite_temp_files(dir, true);
}

/// Restores shielded `.tsundoku.part` filenames inside `dir` back to their tool-native names before resuming.
pub(super) fn unshield_temp_files(dir: &Path) {
    rewrite_temp_files(dir, false);
}

fn rewrite_temp_files(dir: &Path, shield: bool) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            rewrite_temp_files(&path, shield);
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        let Some(name_os) = path.file_name() else {
            continue;
        };
        let name = name_os.to_string_lossy();
        let lower = name.to_ascii_lowercase();
        let target = if shield {
            if lower.ends_with(PART_SUFFIX) {
                continue;
            }
            let mut next = OsString::from(name_os);
            next.push(PART_SUFFIX);
            path.with_file_name(next)
        } else {
            if !lower.ends_with(PART_SUFFIX) {
                continue;
            }
            let trimmed = &name[..name.len() - PART_SUFFIX.len()];
            if trimmed.is_empty() {
                continue;
            }
            path.with_file_name(trimmed)
        };
        if !target.exists() {
            let _ = fs::rename(&path, &target);
        }
    }
}

/// Everything one run of a download needs.
#[derive(Clone)]
pub struct JobSpec {
    pub id: i64,
    pub url: String,
    /// A video's preset. `None` for a post, whose files are downloaded as they are.
    pub preset: Option<Preset>,
    /// Where the file goes.
    pub folder: PathBuf,
    /// Where yt-dlp works: in the destination folder, so finishing is a rename on the same drive. Kept by Stop so
    /// Resume continues the partial files; deleted by Cancel and on success.
    pub temp_folder: PathBuf,
    pub log_path: PathBuf,
    /// Replace a file of the same name (Download Again with the same preset).
    pub overwrite: bool,
    pub yt_dlp: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
    pub deno: Option<PathBuf>,
    /// Where yt-dlp, its Deno and gallery-dl keep their caches, or `None` for their usual folders.
    pub caches: Option<ToolCacheFolder>,
    /// yt-dlp's `--limit-rate`, such as "2M".
    pub rate_limit: Option<String>,
    /// How tools receive browser cookies (`--cookies-from-browser` or ephemeral `--cookies` file), or `None`.
    pub cookies: Option<crate::browsers::CookieAuth>,
    /// Set for a post of images, which gallery-dl downloads.
    pub post: Option<PostJob>,
    /// Set for a file host's link (`hosts`), which Tsundoku downloads itself.
    pub files: Option<FileContents>,
    /// The pause before each of a file host's files after the first, on a site that blocks fast readers (Fanbox:
    /// `DownloadSettings::pause_for`).
    pub files_pause: Option<PauseRange>,
    /// The paths of a shared folder's files picked when not all are (`VideoInfo::picked_shared_files`): the download
    /// takes only those. `None` for the whole folder, and for anything but a file host's link.
    pub picked_files: Option<Vec<String>>,
    /// A file host's link of one file named by a rule (`rules::file_name`): its name without the extension, which the
    /// file keeps.
    pub shared_file_name: Option<String>,
    /// Custom file stem or folder name override chosen before or during download.
    pub custom_name: Option<String>,
    /// What the check window gave a file host's files, by each file's ID (`windowed::caught_link`, `saved_link`), or a
    /// download address pasted: the files saved, or the addresses to try first.
    pub caught_links: Vec<String>,
    /// The download the person just started in the check window, which this run answers for (`window_offer`).
    pub window_offer: Option<super::JobOffer>,
    /// Set for a direct HTTP file download (`direct_runner`).
    pub direct: Option<DirectJob>,
    /// Unpack the archives among the files once downloaded (Settings → Archives), `None` when that's off.
    pub unpack: Option<UnpackJob>,
    /// The files of an earlier run whose archives weren't all unpacked: this run only unpacks them.
    pub unpack_only: Option<DownloadedFiles>,
    /// The password that opens the link, given beside it to the file host's reader or to yt-dlp, when it needs one.
    pub password: Option<Password>,
    /// Extra headers captured from a browser-detected video stream (in memory only, redacted in logs).
    pub stream_headers: Vec<SentHeader>,
    /// Container `cookieStoreId` used with `browser_cookies` to refresh cookies when starting a browser stream.
    pub stream_store_id: Option<String>,
    /// Referring page URL captured for a browser-detected video stream (fallback `Referer` header).
    pub stream_referer: Option<String>,
    /// Clean title stem from the browser tab when naming a detected HLS/DASH stream.
    pub stream_title: Option<String>,
    /// Live bridge to fetch fresh container cookies before launching yt-dlp on a browser stream.
    pub browser_cookies: Option<Arc<dyn BrowserCookies>>,
    /// Explicit or inherited `Browser · Profile · Container` cookie source override.
    pub cookie_source: Option<CookieSource>,
    /// Rule cookies matched by a Folder Rule (`Cookies From`), evaluated under `cookie_source`.
    pub rule_cookies: Option<CookieSource>,
    /// Optional video clip start/end bounds (`yt-dlp --download-sections`; `TSUN-131`).
    pub clip_range: Option<crate::clip::ClipRange>,
    /// Re-encode at clip boundaries (`yt-dlp --force-keyframes-at-cuts`; `TSUN-131`).
    pub exact_cut: bool,
}

impl fmt::Debug for JobSpec {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("JobSpec")
            .field("id", &self.id)
            .field("url", &self.url)
            .field("folder", &self.folder)
            .field("has_stream_headers", &!self.stream_headers.is_empty())
            .field("stream_title", &self.stream_title)
            .finish_non_exhaustive()
    }
}

/// What downloading a post takes beyond a video's needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostJob {
    pub gallery_dl: Option<PathBuf>,
    /// The pause before each file, on a site that blocks fast readers (`sites::paces_downloads`).
    pub pause: Option<PauseRange>,
    /// How many files it downloads, to show progress: those picked, or all the preview found.
    pub files: u32,
    /// The numbers of the files picked when not all are (`VideoInfo::picked_post_files`), for `--range`.
    pub range: Option<Vec<u32>>,
    /// gallery-dl's `-f` format for the files' names (`post_names::gallery_format`), extension included.
    pub file_name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum JobOutcome {
    Finished {
        /// The files made, in order: one for a video, one or more for a post or a file host's link.
        files: Vec<PathBuf>,
        /// Resolution and codecs, such as "1080p · avc1 + mp4a", or the audio's format.
        format: Option<String>,
        /// For a file host's link, the paths in the share (`hosts::shared_path`) of the files it took: a file saved
        /// under another name ("Name (2).zip") can't be told from its saved path, nor an archive from what unpacking
        /// left in its place. Empty for a video or a post.
        shared: Vec<String>,
    },
    Cancelled,
    Failed(DownloadError),
    /// A file host's files that need a person to open its check (`hosts::check`): the download waits for them, with
    /// the files it could download already saved.
    NeedsCheck(BrowserCheck),
    /// A taken browser download needs its browser open for fresh cookies before continuing.
    NeedsBrowser(Option<String>),
    /// Downloaded, but its archives weren't all unpacked: it was stopped while unpacking (`error` is `None`), or one
    /// couldn't be. Resume or Retry unpacks the rest of `files` without downloading again.
    NotUnpacked {
        files: DownloadedFiles,
        error: Option<DownloadError>,
    },
}

pub trait JobRunner: Send + Sync {
    /// Runs the download to its end, or until `cancel` is set.
    fn run(
        &self,
        job: &JobSpec,
        cancel: &CancelToken,
        on_progress: &mut dyn FnMut(DownloadProgress),
    ) -> JobOutcome;
}

/// Downloads with the tools, gallery-dl for a post and yt-dlp for a video, and a file host's files without one.
pub struct ToolRunner;

impl JobRunner for ToolRunner {
    fn run(
        &self,
        job: &JobSpec,
        cancel: &CancelToken,
        on_progress: &mut dyn FnMut(DownloadProgress),
    ) -> JobOutcome {
        if let Some(files) = &job.unpack_only {
            return match &job.unpack {
                Some(unpack) => unpacking::run(
                    job,
                    unpack,
                    files.clone(),
                    None,
                    &SystemDisks,
                    cancel,
                    on_progress,
                ),
                // Unpacking was turned off since: the files are done as they are.
                None => JobOutcome::Finished {
                    shared: files.shared.clone(),
                    files: files.clone().all(),
                    format: None,
                },
            };
        }
        let outcome = match (&job.post, &job.direct, &job.files) {
            (Some(post), _, _) => post_runner::run(job, post, cancel, on_progress),
            (None, Some(direct), _) => direct_runner::run(job, direct, cancel, on_progress),
            (None, None, Some(_)) => file_runner::run(job, cancel, on_progress),
            (None, None, None) => run_yt_dlp(job, cancel, on_progress),
        };
        match (outcome, &job.unpack) {
            (
                JobOutcome::Finished {
                    files,
                    format,
                    shared,
                },
                Some(unpack),
            ) => unpacking::run(
                job,
                unpack,
                DownloadedFiles {
                    settled: Vec::new(),
                    archives: files,
                    shared,
                },
                format,
                &SystemDisks,
                cancel,
                on_progress,
            ),
            (outcome, _) => outcome,
        }
    }
}

/// Makes the destination and temporary folders.
pub(super) fn make_folders(job: &JobSpec) -> Result<(), DownloadError> {
    for folder in [&job.folder, &job.temp_folder] {
        fs::create_dir_all(folder).map_err(|error| DownloadError::Folder {
            path: folder.display().to_string(),
            detail: error.to_string(),
        })?;
    }
    Ok(())
}

fn run_yt_dlp(
    job: &JobSpec,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(DownloadProgress),
) -> JobOutcome {
    let Some(yt_dlp) = &job.yt_dlp else {
        return JobOutcome::Failed(DownloadError::YtDlp {
            error: PreviewError::Tool {
                tool: crate::tools::ToolId::YtDlp,
                error: ToolError::FileMissing {
                    path: "yt-dlp".to_owned(),
                },
            },
        });
    };
    if let Err(error) = make_folders(job) {
        return JobOutcome::Failed(error);
    }
    unshield_temp_files(&job.temp_folder);
    let result_file = job.temp_folder.join("tsundoku-result.json");
    let _ = fs::remove_file(&result_file);
    let _ = fs::remove_file(format!("{}{PART_SUFFIX}", result_file.display()));
    let resolved_headers = resolve_stream_headers(job);
    let args = match arguments_with_headers(job, &result_file, &resolved_headers) {
        Ok(args) => args,
        Err(error) => return JobOutcome::Failed(DownloadError::Preset { error }),
    };
    let mut command = ProgramCommand::new(yt_dlp).args(&args);
    if let Some(caches) = &job.caches {
        let (name, folder) = caches.deno_variable();
        command = command.variable(name, folder);
    }

    // Appended to, so a resumed or retried download keeps the earlier runs' output above.
    let mut log = open_log(&job.log_path);
    write_log(
        &mut log,
        &format!(
            "=== {} yt-dlp {}",
            seconds_since_epoch(),
            redact_log_arguments(&args)
        ),
    );
    on_progress(DownloadProgress::at(DownloadStage::Starting));

    let mut errors = Vec::new();
    let mut meter = progress::YtDlpMeter::new();
    let result = process::run_events(&command, cancel, None, |event| {
        let line = match event {
            RunEvent::Line(line) => line,
            RunEvent::Tick => {
                if let Some(progress) = meter.tick(std::time::Instant::now(), || {
                    post_runner::dir_bytes(&job.temp_folder)
                }) {
                    on_progress(progress);
                }
                return;
            }
        };
        if let Some(progress) = progress::parse_line(line.text()) {
            on_progress(meter.line(progress, std::time::Instant::now()));
            return;
        }
        write_log(&mut log, line.text());
        if let OutputLine::Stderr(text) = line {
            if errors.len() == KEPT_ERROR_LINES {
                errors.remove(0);
            }
            errors.push(text);
        }
    });

    let outcome = match result {
        Err(RunError::Cancelled) => JobOutcome::Cancelled,
        Err(RunError::Start { source, .. }) => JobOutcome::Failed(DownloadError::YtDlp {
            error: PreviewError::Tool {
                tool: crate::tools::ToolId::YtDlp,
                error: start_error(source, yt_dlp),
            },
        }),
        Err(other) => JobOutcome::Failed(DownloadError::Unexpected {
            detail: other.to_string(),
        }),
        Ok(status) if !status.success() => {
            let lines: Vec<&str> = errors.iter().map(String::as_str).collect();
            JobOutcome::Failed(DownloadError::YtDlp {
                error: classify_failure(&lines),
            })
        }
        Ok(_) => read_result(&result_file),
    };
    if !matches!(outcome, JobOutcome::Finished { .. }) {
        shield_temp_files(&job.temp_folder);
    }
    outcome
}

/// yt-dlp's arguments for a download: Tsundoku's own (progress, paths, tools), then the preset's, then the link.
#[cfg(test)]
pub(crate) fn arguments(job: &JobSpec, result_file: &Path) -> Result<Vec<String>, PresetError> {
    let headers = resolve_stream_headers(job);
    arguments_with_headers(job, result_file, &headers)
}

fn sanitize_header_value(raw: &str) -> String {
    raw.chars()
        .filter(|ch| *ch != '\r' && *ch != '\n' && *ch != '\0')
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Resolves browser-stream request headers and refreshes `Cookie` via the live browser bridge when connected.
fn resolve_stream_headers(job: &JobSpec) -> Vec<SentHeader> {
    let mut headers: Vec<SentHeader> = Vec::new();
    for entry in &job.stream_headers {
        let name = entry.name.trim();
        let value = sanitize_header_value(&entry.value);
        if name.is_empty() || value.is_empty() {
            continue;
        }
        if let Some(existing) = headers
            .iter_mut()
            .find(|h| h.name.eq_ignore_ascii_case(name))
        {
            existing.value = value;
        } else {
            headers.push(SentHeader {
                name: name.to_owned(),
                value,
            });
        }
    }
    if let Some(referer) = job.stream_referer.as_deref().map(str::trim)
        && !referer.is_empty()
        && !headers
            .iter()
            .any(|h| h.name.eq_ignore_ascii_case("referer"))
    {
        headers.push(SentHeader {
            name: "Referer".to_owned(),
            value: sanitize_header_value(referer),
        });
    }
    if let Some(cookies_bridge) = &job.browser_cookies
        // Only the browser the stream was found in answers for its site.
        && let Some(fresh) =
            cookies_bridge.cookies_for(&job.url, job.stream_store_id.as_deref(), None)
    {
        let fresh = sanitize_header_value(&fresh);
        if !fresh.is_empty() {
            if let Some(existing) = headers
                .iter_mut()
                .find(|h| h.name.eq_ignore_ascii_case("cookie"))
            {
                existing.value = fresh;
            } else {
                headers.push(SentHeader {
                    name: "Cookie".to_owned(),
                    value: fresh,
                });
            }
        }
    }
    headers
}

/// Formats arguments for logs, redacting `--password` and sensitive `--add-header` values (`Cookie`, `Authorization`).
fn redact_log_arguments(args: &[String]) -> String {
    let mut sanitized = Vec::with_capacity(args.len());
    let mut redact_next_header = false;
    for arg in args {
        if redact_next_header {
            redact_next_header = false;
            if let Some((name, _)) = arg.split_once(':') {
                let lower = name.trim().to_ascii_lowercase();
                if lower == "cookie" || lower == "authorization" {
                    sanitized.push(format!("{}: [redacted]", name.trim()));
                    continue;
                }
            }
        } else if arg == "--add-header" {
            redact_next_header = true;
        }
        sanitized.push(arg.clone());
    }
    passwords::hidden_in_arguments(&sanitized)
}

fn arguments_with_headers(
    job: &JobSpec,
    result_file: &Path,
    stream_headers: &[SentHeader],
) -> Result<Vec<String>, PresetError> {
    let preset = job.preset.as_ref().ok_or(PresetError::NotFound)?;
    let [download_template, postprocess_template] = progress::templates();
    let mut args: Vec<String> = [
        "--ignore-config",
        "--no-playlist",
        "--encoding",
        "utf-8",
        "--newline",
        "--progress",
        "--progress-delta",
        "0.5",
        "--progress-template",
        &download_template,
        "--progress-template",
        &postprocess_template,
        // The final path, once the file is in place. Unlike --print, this keeps yt-dlp's normal output for the log.
        "--print-to-file",
        "after_move:%(.{filepath,height,vcodec,acodec,ext})j",
    ]
    .iter()
    .map(|arg| (*arg).to_owned())
    .collect();
    args.push(result_file.display().to_string());
    args.extend(["-P".to_owned(), format!("home:{}", job.folder.display())]);
    args.extend([
        "-P".to_owned(),
        format!("temp:{}", job.temp_folder.display()),
    ]);
    if let Some(ffmpeg) = &job.ffmpeg {
        args.extend(["--ffmpeg-location".to_owned(), ffmpeg.display().to_string()]);
    }
    if let Some(caches) = &job.caches {
        args.extend(caches.yt_dlp_args());
    }
    match &job.deno {
        Some(deno) => args.extend([
            "--js-runtimes".to_owned(),
            format!("deno:{}", deno.display()),
        ]),
        None => args.push("--no-js-runtimes".to_owned()),
    }
    let has_cookie_header = stream_headers
        .iter()
        .any(|header| header.name.eq_ignore_ascii_case("cookie"));
    if !has_cookie_header && let Some(cookies) = &job.cookies {
        args.extend(cookies.args());
    }
    for header in stream_headers {
        args.extend([
            "--add-header".to_owned(),
            format!("{}: {}", header.name, header.value),
        ]);
    }
    args.extend(
        crate::patreon::yt_dlp_args(&job.url)
            .iter()
            .map(|arg| (*arg).to_owned()),
    );
    if let Some(rate_limit) = &job.rate_limit {
        args.extend(["--limit-rate".to_owned(), rate_limit.clone()]);
    }
    if job.overwrite {
        args.push("--force-overwrites".to_owned());
    }
    if let Some(password) = &job.password {
        args.extend([
            passwords::VIDEO_PASSWORD_OPTION.to_owned(),
            password.reveal().to_owned(),
        ]);
    }
    args.extend(preset.to_args()?);
    // Enforce `.part` temporary files even if a preset's extra arguments attempt something unusual.
    args.push("--part".to_owned());
    if job.post.is_none() && job.direct.is_none() && job.files.is_none() {
        if let Some(clip) = job.clip_range {
            args.extend(["--download-sections".to_owned(), clip.yt_dlp_section()]);
            if job.exact_cut {
                args.push("--force-keyframes-at-cuts".to_owned());
            }
        }
        if let Some(name) = job.custom_name.as_deref().or(job.stream_title.as_deref()) {
            let template = format!("{}.%(ext)s", name.replace('%', "%%"));
            let template = match job.clip_range {
                Some(clip) => crate::clip::append_clip_suffix_to_template(&template, clip),
                None => template,
            };
            args.extend(["-o".to_owned(), template]);
        } else if let Some(clip) = job.clip_range {
            args.extend([
                "-o".to_owned(),
                crate::clip::append_clip_suffix_to_template(&preset.file_name, clip),
            ]);
        }
    }
    // After "--", the link can't be taken for an option.
    args.extend(["--".to_owned(), job.url.clone()]);
    Ok(args)
}

#[derive(Deserialize)]
struct ResultJson {
    filepath: Option<String>,
    height: Option<u32>,
    vcodec: Option<String>,
    acodec: Option<String>,
    ext: Option<String>,
}

fn read_result(result_file: &Path) -> JobOutcome {
    let result: Option<ResultJson> = fs::read_to_string(result_file)
        .ok()
        .and_then(|text| serde_json::from_str(text.lines().last()?).ok());
    match result {
        Some(ResultJson {
            filepath: Some(file_path),
            height,
            vcodec,
            acodec,
            ext,
        }) => JobOutcome::Finished {
            files: vec![PathBuf::from(file_path)],
            format: format_label(height, vcodec.as_deref(), acodec.as_deref(), ext.as_deref()),
            shared: Vec::new(),
        },
        _ => JobOutcome::Failed(DownloadError::NoFile),
    }
}

/// "1080p · avc1 + mp4a" for a video. For audio, its file type ("mp3"): after a conversion, yt-dlp still reports
/// the codec it converted from.
pub(crate) fn format_label(
    height: Option<u32>,
    vcodec: Option<&str>,
    acodec: Option<&str>,
    ext: Option<&str>,
) -> Option<String> {
    let known = |codec: Option<&str>| {
        codec
            .filter(|codec| !matches!(*codec, "none" | "NA" | ""))
            .map(|codec| codec.split('.').next().unwrap_or(codec).to_owned())
    };
    match known(vcodec) {
        Some(video) => {
            let codecs = match known(acodec) {
                Some(audio) => format!("{video} + {audio}"),
                None => video,
            };
            Some(match height {
                Some(height) => format!("{height}p · {codecs}"),
                None => codecs,
            })
        }
        None => ext.map(str::to_owned),
    }
}

pub(super) fn open_log(path: &Path) -> Option<File> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).ok()?;
    }
    OpenOptions::new().create(true).append(true).open(path).ok()
}

/// A log that can't be written is skipped: the download matters more than its log.
pub(super) fn write_log(log: &mut Option<File>, line: &str) {
    if let Some(file) = log
        && writeln!(file, "{line}").is_err()
    {
        *log = None;
    }
}

pub(super) fn seconds_since_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::built_in_presets;

    fn job(preset_id: &str, overwrite: bool) -> JobSpec {
        JobSpec {
            id: 7,
            url: "https://www.youtube.com/watch?v=jNQXAC9IVRw".to_owned(),
            preset: built_in_presets()
                .into_iter()
                .find(|preset| preset.id == preset_id),
            folder: PathBuf::from(r"D:\Videos"),
            temp_folder: PathBuf::from(r"D:\Videos\.tsundoku-7"),
            log_path: PathBuf::from(r"C:\data\logs\7.log"),
            overwrite,
            yt_dlp: Some(PathBuf::from("yt-dlp.exe")),
            ffmpeg: Some(PathBuf::from(r"C:\tools\ffmpeg\ffmpeg.exe")),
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

    #[test]
    fn keeps_yt_dlps_cache_where_chosen() {
        let mut job = job("best-video", false);
        job.caches = Some(ToolCacheFolder::new(PathBuf::from(r"C:\data\cache")));
        let args = arguments(&job, Path::new(r"D:\Videos\.tsundoku-7\result.json")).unwrap();
        assert!(
            args.windows(2)
                .any(|pair| pair == ["--cache-dir", r"C:\data\cache\yt-dlp"])
        );
        assert_eq!(args[args.len() - 1], job.url);
    }

    #[test]
    fn puts_tsundokus_arguments_first_and_the_link_last() {
        let args = arguments(
            &job("best-video", false),
            Path::new(r"D:\Videos\.tsundoku-7\result.json"),
        )
        .unwrap();
        assert_eq!(&args[..2], ["--ignore-config", "--no-playlist"]);
        assert!(
            args.windows(2)
                .any(|pair| pair == ["-P", r"home:D:\Videos"])
        );
        assert!(
            args.windows(2)
                .any(|pair| pair == ["-P", r"temp:D:\Videos\.tsundoku-7"])
        );
        assert!(
            args.windows(2)
                .any(|pair| pair == ["--ffmpeg-location", r"C:\tools\ffmpeg\ffmpeg.exe"])
        );
        assert!(args.contains(&"--no-js-runtimes".to_owned()));
        assert!(!args.contains(&"--force-overwrites".to_owned()));
        let preset_start = args.iter().position(|arg| arg == "-f").unwrap();
        let print = args
            .iter()
            .position(|arg| arg == "--print-to-file")
            .unwrap();
        assert!(
            print < preset_start,
            "the preset comes after Tsundoku's own arguments, so it can override them"
        );
        assert_eq!(
            &args[args.len() - 2..],
            ["--", "https://www.youtube.com/watch?v=jNQXAC9IVRw"]
        );
    }

    #[test]
    fn adds_the_cookies_browser_and_speed_limit_before_the_preset() {
        let mut job = job("best-video", false);
        job.cookies = Some(crate::browsers::CookieAuth::from_browser("firefox"));
        job.rate_limit = Some("2M".to_owned());
        let args = arguments(&job, Path::new("result.json")).unwrap();
        let cookies = args
            .iter()
            .position(|arg| arg == "--cookies-from-browser")
            .unwrap();
        let limit = args.iter().position(|arg| arg == "--limit-rate").unwrap();
        let preset = args.iter().position(|arg| arg == "-f").unwrap();
        assert_eq!(
            (args[cookies + 1].as_str(), args[limit + 1].as_str()),
            ("firefox", "2M")
        );
        assert!(
            cookies < preset && limit < preset,
            "so a preset's extra arguments can change them"
        );
    }

    #[test]
    fn poses_as_chrome_for_a_patreon_post_only() {
        let mut job = job("best-video", false);
        let args = arguments(&job, Path::new("result.json")).unwrap();
        assert!(!args.contains(&"--impersonate".to_owned()));
        job.url = "https://www.patreon.com/posts/video-sketchbook-32452882".to_owned();
        let args = arguments(&job, Path::new("result.json")).unwrap();
        let at = args.iter().position(|arg| arg == "--impersonate").unwrap();
        let preset = args.iter().position(|arg| arg == "-f").unwrap();
        assert_eq!(args[at + 1], "chrome");
        assert!(at < preset, "so a preset's extra arguments can change it");
    }

    #[test]
    fn gives_the_videos_password_but_never_logs_it() {
        let mut job = job("best-video", false);
        job.password = Password::new("youtube-dl");
        let args = arguments(&job, Path::new("result.json")).unwrap();
        let at = args
            .iter()
            .position(|arg| arg == "--video-password")
            .unwrap();
        assert_eq!(args[at + 1], "youtube-dl");
        assert!(
            at < args.iter().position(|arg| arg == "-f").unwrap(),
            "before the preset's"
        );

        // A download's log, as the run writes it, through to Copy Details' report.
        let folder = tempfile::tempdir().unwrap();
        job.folder = folder.path().join("Videos");
        job.temp_folder = job.folder.join(".tsundoku-7");
        job.log_path = folder.path().join("7.log");
        job.yt_dlp = Some(folder.path().join("missing yt-dlp.exe"));
        let outcome = run_yt_dlp(&job, &CancelToken::new(), &mut |_| {});
        assert!(matches!(outcome, JobOutcome::Failed(_)));
        let log = fs::read_to_string(&job.log_path).unwrap();
        assert!(log.contains("--video-password <password>"), "{log}");
        assert!(!log.contains("youtube-dl"), "{log}");
        let report = crate::bug_report::DownloadReport {
            app_version: "0.1.0".to_owned(),
            windows: "Windows 11".to_owned(),
            tools: Vec::new(),
            link: job.url.clone(),
            error: crate::bug_report::ShownError {
                message: "This link needs a password.".to_owned(),
                detail: None,
            },
            log: crate::bug_report::log_tail(&job.log_path, crate::bug_report::LOG_LINES),
            password: job.password.clone(),
        }
        .text(&crate::bug_report::UserNames::new(None, []));
        assert!(report.contains("<password>"), "{report}");
        assert!(!report.contains("youtube-dl"), "{report}");
    }

    #[test]
    fn overwrites_when_asked() {
        let args = arguments(&job("audio-mp3", true), Path::new("result.json")).unwrap();
        assert!(args.contains(&"--force-overwrites".to_owned()));
    }

    #[test]
    fn labels_formats() {
        let av1 = Some("av01.0.00M.08.0.110.05.01.06.0");
        assert_eq!(
            format_label(Some(240), av1, Some("opus"), Some("mkv")).as_deref(),
            Some("240p · av01 + opus")
        );
        assert_eq!(
            format_label(
                Some(1080),
                Some("avc1.640028"),
                Some("mp4a.40.2"),
                Some("mp4")
            )
            .as_deref(),
            Some("1080p · avc1 + mp4a")
        );
        assert_eq!(
            format_label(None, Some("none"), Some("opus"), Some("mp3")).as_deref(),
            Some("mp3")
        );
        assert_eq!(
            format_label(Some(304), None, None, Some("mp4")).as_deref(),
            Some("mp4")
        );
    }

    #[test]
    fn reads_the_final_path() {
        let folder = tempfile::tempdir().unwrap();
        let result_file = folder.path().join("result.json");
        fs::write(
            &result_file,
            r#"{"filepath": "D:\\Videos\\Me at the zoo [jNQXAC9IVRw].mkv", "height": 240, "vcodec": "av01.0", "acodec": "opus", "ext": "mkv"}"#,
        )
        .unwrap();
        assert_eq!(
            read_result(&result_file),
            JobOutcome::Finished {
                files: vec![PathBuf::from(r"D:\Videos\Me at the zoo [jNQXAC9IVRw].mkv")],
                format: Some("240p · av01 + opus".to_owned()),
                shared: Vec::new(),
            }
        );
        assert_eq!(
            read_result(&folder.path().join("missing.json")),
            JobOutcome::Failed(DownloadError::NoFile)
        );
    }

    #[test]
    fn browser_stream_forwards_headers_refreshes_cookies_and_redacts_logs() {
        struct StubCookies;
        impl BrowserCookies for StubCookies {
            fn cookies_for(
                &self,
                _url: &str,
                store_id: Option<&str>,
                _browser: Option<&str>,
            ) -> Option<String> {
                assert_eq!(store_id, Some("firefox-container-2"));
                Some("session=fresh_cookie".to_owned())
            }
        }

        let mut spec = job("best-video", false);
        spec.url = "https://cdn.example.com/v1/master.m3u8".to_owned();
        spec.cookies = Some(crate::browsers::CookieAuth::from_browser("firefox:profile"));
        spec.stream_store_id = Some("firefox-container-2".to_owned());
        spec.stream_referer = Some("https://vod.example.org/watch/1".to_owned());
        spec.stream_title = Some("Great Video 100%".to_owned());
        spec.stream_headers = vec![
            SentHeader {
                name: "User-Agent".to_owned(),
                value: "Mozilla/5.0".to_owned(),
            },
            SentHeader {
                name: "Authorization".to_owned(),
                value: "Bearer top_secret".to_owned(),
            },
            SentHeader {
                name: "Cookie".to_owned(),
                value: "session=stale".to_owned(),
            },
        ];
        spec.browser_cookies = Some(Arc::new(StubCookies));

        let args = arguments(&spec, Path::new(r"C:\tmp\result.json")).unwrap();
        assert!(!args.iter().any(|arg| arg == "--cookies-from-browser"));
        assert!(
            args.windows(2)
                .any(|w| w == ["--add-header", "Referer: https://vod.example.org/watch/1"])
        );
        assert!(
            args.windows(2)
                .any(|w| w == ["--add-header", "Cookie: session=fresh_cookie"])
        );
        assert!(
            args.windows(2)
                .any(|w| w == ["--add-header", "Authorization: Bearer top_secret"])
        );
        assert!(
            args.windows(2)
                .any(|w| w == ["-o", "Great Video 100%%.%(ext)s"])
        );

        let logged = redact_log_arguments(&args);
        assert!(!logged.contains("fresh_cookie"), "{logged}");
        assert!(!logged.contains("top_secret"), "{logged}");
        assert!(logged.contains("Cookie: [redacted]"), "{logged}");
        assert!(logged.contains("Authorization: [redacted]"), "{logged}");
        assert!(
            logged.contains("Referer: https://vod.example.org/watch/1"),
            "{logged}"
        );
    }

    #[test]
    fn enforces_part_flag_after_preset_and_shields_resumes_temp_files() {
        let args = arguments(&job("best-video", false), Path::new("result.json")).unwrap();
        let preset_end = args.iter().position(|arg| arg == "--").unwrap();
        let part_pos = args.iter().rposition(|arg| arg == "--part").unwrap();
        let preset_start = args.iter().position(|arg| arg == "-f").unwrap();
        assert!(part_pos > preset_start && part_pos < preset_end);

        let root = tempfile::tempdir().unwrap();
        let nested = root.path().join("nested");
        fs::create_dir_all(&nested).unwrap();
        let raw_video = nested.join("clip.mp4");
        let already_shielded = root.path().join("0.tsundoku.part");
        let ytdlp_part = root.path().join("video.mp4.part");
        fs::write(&raw_video, b"partial-mp4").unwrap();
        fs::write(&already_shielded, b"partial-direct").unwrap();
        fs::write(&ytdlp_part, b"partial-ytdlp").unwrap();

        shield_temp_files(root.path());
        assert!(!raw_video.exists());
        assert!(!ytdlp_part.exists());
        assert!(nested.join("clip.mp4.tsundoku.part").is_file());
        assert!(root.path().join("video.mp4.part.tsundoku.part").is_file());
        // Already `.tsundoku.part` files are not double-suffixed.
        assert!(already_shielded.is_file());
        assert!(!root.path().join("0.tsundoku.part.tsundoku.part").exists());

        unshield_temp_files(root.path());
        assert!(raw_video.is_file());
        assert!(ytdlp_part.is_file());
        assert!(root.path().join("0").is_file() || already_shielded.is_file());
    }

    #[test]
    fn passes_download_sections_and_safe_suffix_for_clips() {
        let result = Path::new(r"D:\Videos\.tsundoku-7\result.json");
        let clip = crate::clip::ClipRange {
            start_seconds: 3,
            end_seconds: 12,
        };

        // Full video omits clip flags and extra -o override.
        let full_args = arguments(&job("best-video", false), result).unwrap();
        assert!(!full_args.contains(&"--download-sections".to_owned()));
        assert!(!full_args.contains(&"--force-keyframes-at-cuts".to_owned()));
        assert_eq!(
            full_args.iter().filter(|arg| arg.as_str() == "-o").count(),
            1
        );

        // Stream-copy clip emits --download-sections and suffixed -o without re-encoding flag.
        let mut copy_job = job("best-video", false);
        copy_job.clip_range = Some(clip);
        let copy_args = arguments(&copy_job, result).unwrap();
        let section_index = copy_args
            .iter()
            .position(|arg| arg == "--download-sections")
            .expect("has --download-sections");
        assert_eq!(copy_args[section_index + 1], "*00:00:03-00:00:12");
        assert!(!copy_args.contains(&"--force-keyframes-at-cuts".to_owned()));
        assert!(
            copy_args
                .last_chunk::<2>()
                .is_some_and(|tail| tail[0] == "--")
        );
        let out_index = copy_args.iter().rposition(|arg| arg == "-o").unwrap();
        assert!(copy_args[out_index + 1].ends_with(" [00m03s-00m12s].%(ext)s"));

        // Exact cut adds --force-keyframes-at-cuts.
        let mut exact_job = copy_job;
        exact_job.exact_cut = true;
        let exact_args = arguments(&exact_job, result).unwrap();
        assert!(exact_args.contains(&"--force-keyframes-at-cuts".to_owned()));

        // Custom name preserves both custom name and clip suffix.
        let mut renamed_job = exact_job;
        renamed_job.custom_name = Some("Highlights".to_owned());
        let renamed_args = arguments(&renamed_job, result).unwrap();
        let out_index = renamed_args.iter().rposition(|arg| arg == "-o").unwrap();
        assert_eq!(
            renamed_args[out_index + 1],
            "Highlights [00m03s-00m12s].%(ext)s"
        );
    }
}
