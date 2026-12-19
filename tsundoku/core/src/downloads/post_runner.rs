//! Downloading a post of images, such as an Instagram carousel, with gallery-dl: every file of the post, named as
//! Settings → Posts of Images says (`post_names`), into the item's folder. gallery-dl writes the path of each file it saves, which gives the progress and
//! the files made.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::runner::{
    JobOutcome, JobSpec, KEPT_ERROR_LINES, PostJob, make_folders, open_log, seconds_since_epoch,
    shield_temp_files, unshield_temp_files, write_log,
};
use super::{DownloadError, DownloadProgress, DownloadStage};
use crate::cancel::CancelToken;
use crate::gallery::classify_download_failure;
use crate::metadata::PreviewError;
use crate::pixiv_account::{self, GalleryDlConfig};
use crate::pixiv_warning;
use crate::process::{self, OutputLine, ProgramCommand, RunError, RunEvent};
use crate::tools::{ToolId, start_error};

/// What gallery-dl writes for a file it already has, before its path.
const SKIPPED_PREFIX: &str = "# ";
/// How often `PostMeter` emits live transfer speed updates from partial files in `job.temp_folder`.
const SAMPLE_INTERVAL: Duration = Duration::from_millis(500);
/// Floor window when computing an immediate speed upon fast file completion.
const MIN_SPEED_WINDOW: Duration = Duration::from_millis(100);
/// Consecutive zero-byte intervals before smoothing drops to `0 B/s` during pacing sleeps.
const IDLE_TICKS_TO_ZERO: u8 = 2;

pub(super) fn run(
    job: &JobSpec,
    post: &PostJob,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(DownloadProgress),
) -> JobOutcome {
    let Some(gallery_dl) = &post.gallery_dl else {
        return JobOutcome::Failed(DownloadError::YtDlp {
            error: PreviewError::ImagesNotSetUp,
        });
    };
    if let Err(error) = make_folders(job) {
        return JobOutcome::Failed(error);
    }
    unshield_temp_files(&job.temp_folder);
    if let Some(error) = pixiv_warning::refusal(&job.url) {
        return JobOutcome::Failed(DownloadError::YtDlp { error });
    }
    // A Pixiv novel is written as a book, from its text.
    if crate::pixiv_novel::novel_id(&job.url).is_some() {
        return super::novel_runner::run(job, post, cancel, on_progress);
    }
    // Pixiv's sign-in, kept until the run ends, which deletes it.
    let config = pixiv_account::gallery_dl_config(&job.url, job.ffmpeg.as_deref());
    let args = arguments(job, post, config.as_ref());
    let command = ProgramCommand::new(gallery_dl).args(&args);

    // Appended to, so a resumed or retried download keeps the earlier runs' output above.
    let mut log = open_log(&job.log_path);
    write_log(
        &mut log,
        &format!(
            "=== {} gallery-dl {}",
            seconds_since_epoch(),
            args.join(" ")
        ),
    );
    on_progress(DownloadProgress::at(DownloadStage::Starting));

    let mut files = Vec::new();
    let mut errors = Vec::new();
    let mut meter = PostMeter::new(job.temp_folder.clone(), post.files, Instant::now());
    let result = process::run_events(&command, cancel, None, |event| match event {
        RunEvent::Line(line) => {
            write_log(&mut log, line.text());
            match line {
                OutputLine::Stdout(text) => {
                    if let Some(saved) = saved_file(&text) {
                        files.push(saved.path.clone());
                        on_progress(meter.record_file(&saved, Instant::now()));
                    }
                }
                OutputLine::Stderr(text) => {
                    if errors.len() == KEPT_ERROR_LINES {
                        errors.remove(0);
                    }
                    errors.push(text);
                }
            }
        }
        RunEvent::Tick => {
            if let Some(update) = meter.tick(Instant::now()) {
                on_progress(update);
            }
        }
    });

    pixiv_warning::note_download(&job.url, u32::try_from(files.len()).unwrap_or(u32::MAX));
    let outcome = match result {
        Err(RunError::Cancelled) => JobOutcome::Cancelled,
        Err(RunError::Start { source, .. }) => JobOutcome::Failed(DownloadError::YtDlp {
            error: PreviewError::Tool {
                tool: ToolId::GalleryDl,
                error: start_error(source, gallery_dl),
            },
        }),
        Err(other) => JobOutcome::Failed(DownloadError::Unexpected {
            detail: other.to_string(),
        }),
        Ok(status) if !status.success() => {
            let lines: Vec<&str> = errors.iter().map(String::as_str).collect();
            JobOutcome::Failed(DownloadError::YtDlp {
                error: classify_download_failure(status.code(), &lines),
            })
        }
        Ok(_) if files.is_empty() => JobOutcome::Failed(DownloadError::NoFile),
        Ok(_) => JobOutcome::Finished {
            files,
            format: None,
            shared: Vec::new(),
        },
    };
    if !matches!(outcome, JobOutcome::Finished { .. }) {
        shield_temp_files(&job.temp_folder);
    }
    outcome
}

/// gallery-dl's arguments for a post: its files straight into the item's folder under the names Settings gives,
/// partial files in the temporary folder, plain output with one path per line, then the link.
pub(crate) fn arguments(
    job: &JobSpec,
    post: &PostJob,
    config: Option<&GalleryDlConfig>,
) -> Vec<String> {
    let mut args: Vec<String> = [
        // A config file of the user's can't change where files go or what is written.
        "--config-ignore",
        // One line per file, without the progress a terminal gets, in UTF-8 whatever Windows' code page, written
        // as each file is saved.
        "-o",
        "output.mode=pipe",
        "-o",
        r#"output.stdout={"encoding": "utf-8", "line_buffering": true}"#,
    ]
    .iter()
    .map(|arg| (*arg).to_owned())
    .collect();
    args.extend([
        "-o".to_owned(),
        "downloader.part=true".to_owned(),
        "-o".to_owned(),
        format!("downloader.part-directory={}", job.temp_folder.display()),
        // Exactly this folder, without gallery-dl's own subfolders.
        "--directory".to_owned(),
        job.folder.display().to_string(),
        "--filename".to_owned(),
        post.file_name.clone(),
    ]);
    if let Some(range) = &post.range {
        // Only the files picked, by their place in the post, which the preview listed in the same order.
        let numbers: Vec<String> = range.iter().map(u32::to_string).collect();
        args.extend(["--range".to_owned(), numbers.join(",")]);
    }
    if let Some(cookies) = &job.cookies {
        args.extend(cookies.args());
    }
    if let Some(caches) = &job.caches {
        args.extend(caches.gallery_dl_args());
    }
    if let Some(rate_limit) = &job.rate_limit {
        args.extend(["--limit-rate".to_owned(), rate_limit.clone()]);
    }
    if let Some(pause) = post.pause {
        // Before each file, and between the requests that find them.
        args.extend(["--sleep".to_owned(), pause.to_arg()]);
        args.extend(["--sleep-request".to_owned(), pause.to_arg()]);
    }
    if job.overwrite {
        args.push("--no-skip".to_owned());
    }
    if let Some(config) = config {
        args.extend(config.args());
    }
    // After "--", the link can't be taken for an option.
    args.extend(["--".to_owned(), job.url.clone()]);
    args
}

/// A line written by `gallery-dl`: either newly saved or already on disk (`# <path>`).
#[derive(Debug, PartialEq, Eq)]
struct SavedLine {
    path: PathBuf,
    skipped: bool,
}

/// The file a line of gallery-dl's output names: one it saved, or one it already had ("# " and its path).
fn saved_file(line: &str) -> Option<SavedLine> {
    let (skipped, raw) = match line.strip_prefix(SKIPPED_PREFIX) {
        Some(rest) => (true, rest),
        None => (false, line),
    };
    let path = raw.trim();
    (!path.is_empty()).then(|| SavedLine {
        path: PathBuf::from(path),
        skipped,
    })
}

fn file_fraction(done: usize, expected: u32) -> Option<f64> {
    (expected > 0).then(|| (done as f64 / f64::from(expected)).min(1.0))
}

/// Sums regular file byte lengths inside `dir`, ignoring missing or transient entries while `gallery-dl` writes.
fn dir_bytes(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_file() {
            total = total.saturating_add(entry.metadata().map_or(0, |meta| meta.len()));
        } else if file_type.is_dir() {
            total = total.saturating_add(dir_bytes(&entry.path()));
        }
    }
    total
}

/// Measures transferred bytes and transfer speed for a `gallery-dl` run by sampling `job.temp_folder` partial files
/// together with completed output files, so resuming `.part` files and file moves never double-count or spike.
struct PostMeter {
    temp_folder: PathBuf,
    expected_files: u32,
    done_files: usize,
    completed_bytes: u64,
    high_water: u64,
    transferred_bytes: u64,
    last_report: Instant,
    bytes_since_report: u64,
    speed: Option<f64>,
    idle_ticks: u8,
}

impl PostMeter {
    fn new(temp_folder: PathBuf, expected_files: u32, now: Instant) -> Self {
        let initial_temp_bytes = dir_bytes(&temp_folder);
        Self {
            temp_folder,
            expected_files,
            done_files: 0,
            completed_bytes: 0,
            high_water: initial_temp_bytes,
            transferred_bytes: 0,
            last_report: now,
            bytes_since_report: 0,
            speed: None,
            idle_ticks: 0,
        }
    }

    fn sample_bytes(&mut self) {
        let observed = self
            .completed_bytes
            .saturating_add(dir_bytes(&self.temp_folder));
        let delta = observed.saturating_sub(self.high_water);
        if delta > 0 {
            self.high_water = observed;
            self.transferred_bytes = self.transferred_bytes.saturating_add(delta);
            self.bytes_since_report = self.bytes_since_report.saturating_add(delta);
        }
    }

    fn update_speed(&mut self, bytes: u64, elapsed: Duration) {
        let secs = elapsed.max(MIN_SPEED_WINDOW).as_secs_f64();
        let instant = bytes as f64 / secs;
        self.speed = Some(
            self.speed
                .filter(|prev| *prev > 0.0)
                .map_or(instant, |prev| prev * 0.7 + instant * 0.3),
        );
        self.idle_ticks = 0;
    }

    fn tick(&mut self, now: Instant) -> Option<DownloadProgress> {
        let elapsed = now.saturating_duration_since(self.last_report);
        if elapsed < SAMPLE_INTERVAL {
            return None;
        }
        self.sample_bytes();
        self.last_report = now;
        if self.bytes_since_report > 0 {
            let bytes = self.bytes_since_report;
            self.bytes_since_report = 0;
            self.update_speed(bytes, elapsed);
            return Some(self.progress());
        }
        if let Some(prev) = self.speed
            && prev > 0.0
        {
            self.idle_ticks = self.idle_ticks.saturating_add(1);
            self.speed = Some(if self.idle_ticks >= IDLE_TICKS_TO_ZERO {
                0.0
            } else {
                prev * 0.5
            });
            return Some(self.progress());
        }
        None
    }

    fn record_file(&mut self, saved: &SavedLine, now: Instant) -> DownloadProgress {
        self.done_files = self.done_files.saturating_add(1);
        if !saved.skipped {
            let size = fs::metadata(&saved.path).map_or(0, |meta| meta.len());
            self.completed_bytes = self.completed_bytes.saturating_add(size);
            self.sample_bytes();
            let elapsed = now.saturating_duration_since(self.last_report);
            if self.bytes_since_report > 0
                && (elapsed >= SAMPLE_INTERVAL || self.speed.is_none_or(|speed| speed == 0.0))
            {
                let bytes = self.bytes_since_report;
                self.bytes_since_report = 0;
                self.last_report = now;
                self.update_speed(bytes, elapsed);
            }
        }
        self.progress()
    }

    fn progress(&self) -> DownloadProgress {
        DownloadProgress {
            // A post can hold more files than its preview counted.
            fraction: (self.done_files > 0)
                .then(|| file_fraction(self.done_files, self.expected_files))
                .flatten(),
            downloaded_bytes: (self.transferred_bytes > 0).then_some(self.transferred_bytes),
            total_bytes: None,
            speed: self.speed,
            eta: None,
            files_done: (self.done_files > 0).then_some(self.done_files as u32),
            files_total: (self.expected_files > 0).then_some(self.expected_files),
            ..DownloadProgress::at(DownloadStage::Downloading)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::PauseRange;

    fn job(pause: Option<PauseRange>, overwrite: bool) -> (JobSpec, PostJob) {
        let job = JobSpec {
            id: 9,
            url: "https://www.instagram.com/p/DfPQchkG1tg/".to_owned(),
            preset: None,
            folder: PathBuf::from(r"D:\Pictures\Instagram"),
            temp_folder: PathBuf::from(r"D:\Pictures\Instagram\.tsundoku-9"),
            log_path: PathBuf::from(r"C:\data\logs\9.log"),
            overwrite,
            yt_dlp: None,
            ffmpeg: None,
            deno: None,
            caches: None,
            rate_limit: Some("2M".to_owned()),
            cookies: Some(crate::browsers::CookieAuth::from_browser(
                "firefox:C:\\Profiles\\main",
            )),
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
        };
        let post = PostJob {
            gallery_dl: Some(PathBuf::from("gallery-dl.exe")),
            pause,
            files: 3,
            range: None,
            file_name: "{username|'natgeo'} 2026-11-04 DfPQchkG1tg {num|filename}.{extension}"
                .to_owned(),
        };
        (job, post)
    }

    fn pair<'a>(args: &'a [String], option: &str) -> Option<&'a str> {
        args.windows(2)
            .find(|pair| pair[0] == option)
            .map(|pair| pair[1].as_str())
    }

    #[test]
    fn keeps_gallery_dls_cache_where_chosen() {
        let (mut job, post) = job(None, false);
        assert!(
            !arguments(&job, &post, None)
                .iter()
                .any(|arg| arg.starts_with("cache.file="))
        );
        job.caches = Some(crate::tools::ToolCacheFolder::new(PathBuf::from(
            r"C:\data\cache",
        )));
        let args = arguments(&job, &post, None);
        assert!(args.contains(&r"cache.file=C:\data\cache\gallery-dl\cache.sqlite3".to_owned()));
        assert_eq!(args[args.len() - 1], job.url);
    }

    #[test]
    fn saves_into_the_folder_and_ends_with_the_link() {
        let (job, post) = job(Some(PauseRange { min: 10, max: 20 }), false);
        let args = arguments(&job, &post, None);
        assert_eq!(args[0], "--config-ignore");
        assert_eq!(pair(&args, "--directory"), Some(r"D:\Pictures\Instagram"));
        assert_eq!(
            pair(&args, "--filename"),
            Some("{username|'natgeo'} 2026-11-04 DfPQchkG1tg {num|filename}.{extension}")
        );
        assert!(args.contains(&"downloader.part=true".to_owned()));
        assert!(
            args.contains(
                &r"downloader.part-directory=D:\Pictures\Instagram\.tsundoku-9".to_owned()
            )
        );
        assert_eq!(
            pair(&args, "--cookies-from-browser"),
            Some("firefox:C:\\Profiles\\main")
        );
        assert_eq!(pair(&args, "--limit-rate"), Some("2M"));
        assert_eq!(pair(&args, "--sleep"), Some("10-20"));
        assert_eq!(pair(&args, "--sleep-request"), Some("10-20"));
        assert!(!args.contains(&"--no-skip".to_owned()));
        assert_eq!(
            &args[args.len() - 2..],
            ["--", "https://www.instagram.com/p/DfPQchkG1tg/"]
        );
    }

    #[test]
    fn downloads_only_the_files_picked() {
        let (job, mut post) = job(None, false);
        assert_eq!(pair(&arguments(&job, &post, None), "--range"), None);
        post.range = Some(vec![1, 3, 6]);
        let args = arguments(&job, &post, None);
        assert_eq!(pair(&args, "--range"), Some("1,3,6"));
        assert_eq!(
            &args[args.len() - 2..],
            ["--", "https://www.instagram.com/p/DfPQchkG1tg/"]
        );
    }

    #[test]
    fn pauses_only_when_asked_and_replaces_files_when_asked() {
        let (job, post) = job(None, true);
        let args = arguments(&job, &post, None);
        assert_eq!(pair(&args, "--sleep"), None);
        assert!(args.contains(&"--no-skip".to_owned()));
    }

    #[test]
    fn reads_saved_and_skipped_files() {
        assert_eq!(
            saved_file(r"D:\Pictures\Instagram\3780_1.jpg"),
            Some(SavedLine {
                path: PathBuf::from(r"D:\Pictures\Instagram\3780_1.jpg"),
                skipped: false,
            })
        );
        assert_eq!(
            saved_file(r"# D:\Pictures\Instagram\3780_2.jpg"),
            Some(SavedLine {
                path: PathBuf::from(r"D:\Pictures\Instagram\3780_2.jpg"),
                skipped: true,
            })
        );
        assert_eq!(saved_file("  "), None);
    }

    #[test]
    fn counts_progress_by_files() {
        assert_eq!(file_fraction(1, 4), Some(0.25));
        assert_eq!(file_fraction(5, 4), Some(1.0));
        assert_eq!(file_fraction(1, 0), None);
    }

    #[test]
    fn post_meter_measures_part_growth_moves_and_pacing_idle() {
        let root = std::env::temp_dir().join(format!(
            "tsundoku-post-meter-{}-{}",
            std::process::id(),
            seconds_since_epoch()
        ));
        let temp = root.join("temp");
        let dest = root.join("out");
        fs::create_dir_all(&temp).unwrap();
        fs::create_dir_all(&dest).unwrap();

        // Pre-existing `.part` bytes from a resumed download do not count as new transfer speed.
        let part = temp.join("1.part");
        fs::write(&part, vec![0u8; 400]).unwrap();

        let t0 = Instant::now();
        let mut meter = PostMeter::new(temp.clone(), 2, t0);
        assert_eq!(meter.tick(t0 + Duration::from_millis(200)), None);

        // Appending 1,000 bytes in 500 ms yields ~2,000 B/s.
        fs::write(&part, vec![0u8; 1_400]).unwrap();
        let p1 = meter.tick(t0 + Duration::from_millis(500)).unwrap();
        assert_eq!(p1.downloaded_bytes, Some(1_000));
        assert_eq!(p1.total_bytes, None);
        assert!((p1.speed.unwrap() - 2_000.0).abs() < 1.0);

        // Moving the finished part file to `dest` and announcing it must not double-count.
        let out1 = dest.join("1.jpg");
        fs::rename(&part, &out1).unwrap();
        let p2 = meter.record_file(
            &SavedLine {
                path: out1,
                skipped: false,
            },
            t0 + Duration::from_millis(550),
        );
        assert_eq!(p2.fraction, Some(0.5));
        assert_eq!(p2.downloaded_bytes, Some(1_000));

        // Pacing sleep with zero new bytes decays then settles cleanly to 0 B/s.
        let idle1 = meter.tick(t0 + Duration::from_millis(1_000)).unwrap();
        assert!((idle1.speed.unwrap() - 1_000.0).abs() < 1.0);
        let idle2 = meter.tick(t0 + Duration::from_millis(1_500)).unwrap();
        assert_eq!(idle2.speed, Some(0.0));
        assert_eq!(meter.tick(t0 + Duration::from_millis(2_000)), None);

        // Skipped file advances fraction without counting its size as transferred bytes.
        let out2 = dest.join("2.jpg");
        fs::write(&out2, vec![0u8; 5_000]).unwrap();
        let p3 = meter.record_file(
            &SavedLine {
                path: out2,
                skipped: true,
            },
            t0 + Duration::from_millis(2_100),
        );
        assert_eq!(p3.fraction, Some(1.0));
        assert_eq!(p3.downloaded_bytes, Some(1_000));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn post_meter_caps_immediate_speed_on_fast_completion() {
        let root = std::env::temp_dir().join(format!(
            "tsundoku-post-fast-{}-{}",
            std::process::id(),
            seconds_since_epoch()
        ));
        let temp = root.join("temp");
        let dest = root.join("out");
        fs::create_dir_all(&temp).unwrap();
        fs::create_dir_all(&dest).unwrap();

        let t0 = Instant::now();
        let mut meter = PostMeter::new(temp, 1, t0);
        let file = dest.join("fast.jpg");
        fs::write(&file, vec![0u8; 50_000]).unwrap();

        let progress = meter.record_file(
            &SavedLine {
                path: file,
                skipped: false,
            },
            t0 + Duration::from_millis(5),
        );
        assert_eq!(progress.downloaded_bytes, Some(50_000));
        // 50,000 bytes floored by 100 ms = 500,000 B/s rather than 10,000,000 B/s.
        assert!((progress.speed.unwrap() - 500_000.0).abs() < 1.0);

        let _ = fs::remove_dir_all(&root);
    }
}
