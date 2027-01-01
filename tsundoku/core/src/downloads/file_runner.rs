//! Downloading a file host's link (`hosts`) without a tool: every file of the share, one after another, into the
//! item's folder, a shared folder keeping its own folders. Each file downloads into the item's temporary folder,
//! continuing what an earlier run left there, is decrypted as it arrives (MEGA), checked once complete (MEGA's MAC,
//! MediaFire's SHA-256), then moved into place. A file behind a check only a person can pass (`hosts::check`) is
//! left for later while the others download, and the run ends asking for the check.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use md5::Md5;
use reqwest::StatusCode;
use reqwest::blocking::Client;
use reqwest::header::{CONTENT_DISPOSITION, RANGE};
use sha1::Sha1;
use sha2::{Digest, Sha256};

use super::file_answer;
use super::runner::{JobOutcome, JobSpec, make_folders, open_log, seconds_since_epoch, write_log};
use super::{DownloadError, DownloadProgress, DownloadStage};
use crate::cancel::CancelToken;
use crate::debug_log;
use crate::hosts::check::{BrowserCheck, CheckPage};
use crate::hosts::windowed::Caught;
use crate::hosts::{self, Address, FileCheck, FileSource, Host, Page, RemoteFile, mega};
use crate::metadata::PreviewError;
use crate::rolling_rate::RollingRate;

/// How much is read from the network or the disk at a time.
pub(super) const BUFFER_SIZE: usize = 256 * 1024;
/// How many times a server that can't be reached is asked again at once (`send`).
const CONNECT_RETRIES: u32 = 2;
/// How often progress is reported.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(500);
/// How often a host's countdown looks whether the download was stopped.
const COUNTDOWN_TICK: Duration = Duration::from_millis(100);

/// Returned by `Meter::add` when the download was cancelled.
pub(super) struct Cancelled;

impl From<Cancelled> for Stop {
    fn from(_: Cancelled) -> Self {
        Self::Cancelled
    }
}

/// Why a run ended early.
enum Stop {
    Cancelled,
    Failed(DownloadError),
    /// Files a person has to open the check for; the others are downloaded.
    Check(BrowserCheck),
}

impl From<DownloadError> for Stop {
    fn from(error: DownloadError) -> Self {
        Self::Failed(error)
    }
}

impl From<PreviewError> for Stop {
    fn from(error: PreviewError) -> Self {
        match error {
            PreviewError::Cancelled => Self::Cancelled,
            error => Self::Failed(DownloadError::YtDlp { error }),
        }
    }
}

pub(super) fn run(
    job: &JobSpec,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(DownloadProgress),
) -> JobOutcome {
    // Appended to, so a resumed or retried download keeps the earlier runs' lines above.
    let mut log = open_log(&job.log_path);
    let outcome = download(job, cancel, &mut log, on_progress);
    match outcome {
        Ok(saved) => {
            let (files, shared) = saved.into_iter().unzip();
            JobOutcome::Finished {
                files,
                format: None,
                shared,
            }
        }
        Err(Stop::Cancelled) => JobOutcome::Cancelled,
        Err(Stop::Check(check)) => {
            write_log(
                &mut log,
                &format!(
                    "waiting for a person to open {}'s check ({} files)",
                    check.site,
                    check.pages.len()
                ),
            );
            JobOutcome::NeedsCheck(check)
        }
        Err(Stop::Failed(error)) => {
            write_log(&mut log, &format!("failed: {error}"));
            JobOutcome::Failed(error)
        }
    }
}

/// Downloads the job's files, answering each one saved with its path in the share (`hosts::shared_path`).
fn download(
    job: &JobSpec,
    cancel: &CancelToken,
    log: &mut Option<File>,
    on_progress: &mut dyn FnMut(DownloadProgress),
) -> Result<Vec<(PathBuf, String)>, Stop> {
    make_folders(job)?;
    // The part after "#" is MEGA's key, which stays out of the log.
    let link = job.url.split('#').next().unwrap_or_default();
    write_log(log, &format!("=== {} {link}", seconds_since_epoch()));
    on_progress(DownloadProgress::at(DownloadStage::Starting));

    let host = Host::of(&job.url).ok_or(PreviewError::UnsupportedSite)?;
    let client = hosts::client_for(host)?;
    let share = host.read(&client, &job.url, job.password.as_ref(), cancel)?;
    let paths: Vec<String> = share
        .files
        .iter()
        .map(|file| hosts::shared_path(&file.path))
        .collect();
    let taken = taken_files(&paths, job.picked_files.as_deref());
    let picked_bytes: u64 = taken
        .indexes
        .iter()
        .map(|&index| share.files[index].size)
        .sum();
    write_log(
        log,
        &match job.picked_files {
            Some(_) => format!(
                "{} files, {} bytes; {} picked, {picked_bytes} bytes",
                share.files.len(),
                share.total_bytes(),
                taken.indexes.len()
            ),
            None => format!("{} files, {} bytes", share.files.len(), share.total_bytes()),
        },
    );
    for path in &taken.gone {
        write_log(log, &format!("{path}: picked, but no longer in the folder"));
    }
    // The files picked are all gone: downloading the rest of the folder instead would surprise.
    if taken.indexes.is_empty() {
        return Err(DownloadError::PickedFilesGone.into());
    }

    let rate = job.rate_limit.as_deref().and_then(bytes_per_second);
    let mut meter = Meter::new(picked_bytes, rate);
    if taken.indexes.len() > 1 {
        meter.set_files_total(taken.indexes.len() as u32);
    }
    let mut saved = Vec::new();
    // Files behind a check only a person can pass, left for later.
    let mut behind: Option<BrowserCheck> = None;
    // A rule's name only for a share of one file, which might have become a folder since it was added.
    let single_name = job
        .shared_file_name
        .as_deref()
        .filter(|_| share.files.len() == 1);
    let multi_folder = job.custom_name.as_deref().filter(|_| share.files.len() > 1);
    let common_top = multi_folder.and_then(|_| common_share_top(&paths));
    let last_index = taken.indexes.last().copied();
    // A paced site's files wait a moment after the first one fetched (Fanbox's).
    let mut fetched_one = false;
    // Each file keeps its place in the whole share for its part file's name, so a stopped download continues the
    // right one whatever was picked since.
    for &index in &taken.indexes {
        let listed = &share.files[index];
        let share_path = || paths[index].clone();
        let last = Some(index) == last_index;
        let mut file = listed.clone();
        if let Some(folder_name) = multi_folder {
            file.path = renamed_share_path(&file.path, common_top.as_deref(), folder_name);
        }
        // A file read through the window has its size and name once its download answers.
        let size_known = file.size > 0 || !file.source.size_may_be_unknown();
        let page = CheckPage::for_file(&share, listed);
        let offer = job.window_offer.as_ref().filter(|offer| {
            page.as_ref()
                .is_some_and(|page| page.file_id() == offer.file_id)
        });
        let caught = page
            .as_ref()
            .and_then(|page| page.caught_in(&job.caught_links));

        // A file the check window saved only has to be moved into place.
        if offer.is_none()
            && let Some(Caught::Saved(window_file)) = caught
            && let Ok(metadata) = fs::metadata(window_file)
            && metadata.is_file()
        {
            if !size_known {
                file.size = metadata.len();
                meter.grow(file.size);
                if let Some(name) = window_file.file_name() {
                    let raw = name.to_string_lossy();
                    file.path =
                        PathBuf::from(hosts::safe_name(super::runner::strip_part_suffix(&raw)));
                }
            }
            let destination = destination_of(&job.folder, &file.path, single_name);
            write_log(
                log,
                &format!(
                    "{}: saved in the check window, {} bytes",
                    file.path.display(),
                    file.size
                ),
            );
            meter.skip(file.size);
            meter.record_file_done();
            if last {
                on_progress(DownloadProgress::at(DownloadStage::Finishing));
            }
            saved.push((place(window_file, &destination)?, share_path()));
            continue;
        }
        // A Fanbox image whose server says no size is named after its post and its place in it: a file of its name is
        // it, downloaded by a run before this one.
        if !size_known
            && matches!(file.source, FileSource::Fanbox(_))
            && let Some((there, length)) = already_named(job, &file, single_name)
        {
            write_log(
                log,
                &format!("{}: already in the folder", file.path.display()),
            );
            meter.grow(length);
            meter.skip(length);
            meter.record_file_done();
            saved.push((there, share_path()));
            continue;
        }
        if size_known && let Some(there) = already_there(job, &file, single_name) {
            write_log(
                log,
                &format!("{}: already in the folder", file.path.display()),
            );
            meter.skip(file.size);
            meter.record_file_done();
            saved.push((there, share_path()));
            continue;
        }

        if let Some(pause) = job.files_pause.filter(|_| fetched_one) {
            pause_between(pause.random(), cancel)?;
        }
        fetched_one = true;
        let part = super::runner::part_path(&job.temp_folder, &index.to_string());
        super::runner::migrate_legacy_part(&job.temp_folder.join(format!("{index}.part")), &part);
        let offset = fs::metadata(&part).map_or(0, |metadata| metadata.len());
        // The address the window offered, or one it gave before: asked first, and kept only when it's strictly the
        // file. Anything else leaves an offered file to the window, and a file it gave before to its host.
        let given = match (offer, caught) {
            (Some(offer), _) => Some((offer.offer.address.as_str(), offer.offer.total)),
            (None, Some(Caught::Address(address))) => {
                Some((address, size_known.then_some(file.size)))
            }
            _ => None,
        };
        let mut opened = None;
        if let Some((address, expected)) = given {
            let answer = open_file(&client, host, address, offset, expected, cancel)?;
            match (answer, offer) {
                (Some(answer), Some(offer)) if offer.fetch() => opened = Some(answer),
                (Some(answer), None) => opened = Some(answer),
                (answer, Some(offer)) => {
                    if answer.is_none() {
                        offer.leave_to_window();
                    }
                    write_log(
                        log,
                        &format!("{}: left to the check window", file.path.display()),
                    );
                    if let Some(page) = page {
                        behind
                            .get_or_insert_with(|| BrowserCheck {
                                site: host.name().to_owned(),
                                pages: Vec::new(),
                            })
                            .pages
                            .push(page);
                    }
                    continue;
                }
                (None, None) => {}
            }
        }
        if let Some(answer) = &opened {
            write_log(
                log,
                &format!(
                    "{}: the address the check window gave answered with the file",
                    file.path.display()
                ),
            );
            if !size_known {
                file.size = answer.total;
                meter.grow(file.size);
                let name = answer
                    .name
                    .clone()
                    .or_else(|| offer.and_then(|offer| offer.offer.name.clone()))
                    .or_else(|| last_segment(&answer.url));
                if let Some(name) = name {
                    file.path = PathBuf::from(hosts::safe_name(&name));
                }
                if let Some(there) = already_there(job, &file, single_name) {
                    write_log(
                        log,
                        &format!("{}: already in the folder", file.path.display()),
                    );
                    meter.skip(file.size);
                    saved.push((there, share_path()));
                    continue;
                }
            }
        }
        let destination = destination_of(&job.folder, &file.path, single_name);

        let fetched = match opened {
            Some(answer) => {
                let address = Address {
                    url: answer.url.clone(),
                    check: file.source.known_check(),
                };
                write_log(
                    log,
                    &format!("{}: {} bytes", file.path.display(), file.size),
                );
                fetch(
                    &client,
                    host,
                    &address,
                    &mut || Ok(file.source.address(&client, cancel)?),
                    &file,
                    &part,
                    Some(answer.response),
                    cancel,
                    &mut meter,
                    log,
                    on_progress,
                )
                .map(|()| address)
            }
            None => file
                .source
                .countdown(&client, cancel)
                .map_err(Stop::from)
                .and_then(|countdown| match countdown {
                    Some(countdown) => {
                        write_log(
                            log,
                            &format!(
                                "{}: {}'s countdown, {} s",
                                file.path.display(),
                                host.name(),
                                countdown.as_secs()
                            ),
                        );
                        wait_out(countdown, cancel, on_progress)
                    }
                    None => Ok(()),
                })
                .and_then(|()| file.source.address(&client, cancel).map_err(Stop::from))
                .and_then(|address| {
                    write_log(
                        log,
                        &format!("{}: {} bytes", file.path.display(), file.size),
                    );
                    fetch(
                        &client,
                        host,
                        &address,
                        &mut || Ok(file.source.address(&client, cancel)?),
                        &file,
                        &part,
                        None,
                        cancel,
                        &mut meter,
                        log,
                        on_progress,
                    )
                    .map(|()| address)
                }),
        };
        let address = match fetched {
            Ok(address) => address,
            Err(stop) => {
                let page = behind_check(stop, page)?;
                write_log(
                    log,
                    &format!("{}: behind a check, left for later", file.path.display()),
                );
                behind
                    .get_or_insert_with(|| BrowserCheck {
                        site: host.name().to_owned(),
                        pages: Vec::new(),
                    })
                    .pages
                    .push(page);
                continue;
            }
        };
        // Checking a file and moving it is quick between a folder's files, so only the last one shows Finishing.
        if last {
            on_progress(DownloadProgress::at(DownloadStage::Finishing));
        }
        if !check(&address.check, &part, cancel)? {
            // A damaged file is downloaded again from the start.
            let _ = fs::remove_file(&part);
            return Err(DownloadError::Damaged {
                file: file.path.display().to_string(),
            }
            .into());
        }
        saved.push((place(&part, &destination)?, share_path()));
        meter.record_file_done();
        if !last && taken.indexes.len() > 1 {
            on_progress(meter.progress());
        }
    }
    if let Some(check) = behind {
        return Err(Stop::Check(check));
    }
    on_progress(DownloadProgress::at(DownloadStage::Finishing));
    Ok(saved)
}

/// Which of a share's files a download takes, by their place in the share.
#[derive(Debug, PartialEq, Eq)]
struct Taken {
    indexes: Vec<usize>,
    /// The paths picked that the share no longer has.
    gone: Vec<String>,
}

/// Which of a share's files, given by their paths (`hosts::shared_path`), a download takes: every one, or those whose
/// path was `picked` (`JobSpec::picked_files`). Files with the same path go together.
fn taken_files(paths: &[String], picked: Option<&[String]>) -> Taken {
    let Some(picked) = picked else {
        return Taken {
            indexes: (0..paths.len()).collect(),
            gone: Vec::new(),
        };
    };
    let wanted: HashSet<&str> = picked.iter().map(String::as_str).collect();
    let listed: HashSet<&str> = paths.iter().map(String::as_str).collect();
    Taken {
        indexes: paths
            .iter()
            .enumerate()
            .filter(|(_, path)| wanted.contains(path.as_str()))
            .map(|(index, _)| index)
            .collect(),
        gone: picked
            .iter()
            .filter(|path| !listed.contains(path.as_str()))
            .cloned()
            .collect(),
    }
}

/// Where `file` already is in the download's folder, with its size: it isn't downloaded again.
fn already_there(job: &JobSpec, file: &RemoteFile, single_name: Option<&str>) -> Option<PathBuf> {
    let destination = destination_of(&job.folder, &file.path, single_name);
    fs::metadata(&destination)
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() == file.size)
        .then_some(destination)
}

/// Where a file of `file`'s name already is in the download's folder, with its length, when it isn't empty.
fn already_named(
    job: &JobSpec,
    file: &RemoteFile,
    single_name: Option<&str>,
) -> Option<(PathBuf, u64)> {
    let destination = destination_of(&job.folder, &file.path, single_name);
    let length = fs::metadata(&destination)
        .ok()
        .filter(|metadata| metadata.is_file() && metadata.len() > 0)?
        .len();
    Some((destination, length))
}

/// The last part of an address's path, as a file's name.
fn last_segment(address: &str) -> Option<String> {
    reqwest::Url::parse(address)
        .ok()?
        .path_segments()?
        .next_back()
        .filter(|segment| !segment.is_empty())
        .map(hosts::percent_decode)
}

/// Waits out a host's countdown before a free download, showing the seconds left.
/// Waits `pause` between two of a paced site's files, unless the download is stopped meanwhile.
fn pause_between(pause: Duration, cancel: &CancelToken) -> Result<(), Stop> {
    let end = Instant::now() + pause;
    while Instant::now() < end {
        if cancel.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        thread::sleep(PAUSE_TICK.min(end.saturating_duration_since(Instant::now())));
    }
    Ok(())
}

/// How often a pause between files looks for a stop.
const PAUSE_TICK: Duration = Duration::from_millis(100);

fn wait_out(
    countdown: Duration,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(DownloadProgress),
) -> Result<(), Stop> {
    let start = Instant::now();
    let mut shown = None;
    loop {
        if cancel.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        let elapsed = start.elapsed();
        let Some(left) = countdown
            .checked_sub(elapsed)
            .filter(|left| !left.is_zero())
        else {
            return Ok(());
        };
        let seconds_left = left.as_secs() + u64::from(left.subsec_nanos() > 0);
        if shown != Some(seconds_left) {
            shown = Some(seconds_left);
            on_progress(DownloadProgress {
                fraction: Some(elapsed.as_secs_f64() / countdown.as_secs_f64()),
                eta: Some(seconds_left),
                ..DownloadProgress::at(DownloadStage::Countdown)
            });
        }
        thread::sleep(COUNTDOWN_TICK.min(left));
    }
}

/// The page to open for a file the host put behind a check only a person can pass, or the run's end as it was.
fn behind_check(stop: Stop, page: Option<CheckPage>) -> Result<CheckPage, Stop> {
    match (&stop, page) {
        (
            Stop::Failed(DownloadError::YtDlp {
                error: PreviewError::BrowserCheck { .. },
            }),
            Some(page),
        ) => Ok(page),
        _ => Err(stop),
    }
}

/// The answer to the run's own first request for an address the check window gave, kept when it's strictly the file.
struct Opened {
    response: reqwest::blocking::Response,
    /// Where it ended up, after redirects.
    url: String,
    /// The whole file's size.
    total: u64,
    /// From its Content-Disposition.
    name: Option<String>,
}

/// Asks `host` for the file at `url`, an address the check window gave, as every request is asked: from `offset`,
/// saying it's Tsundoku, nothing else changed. `None` unless the answer is strictly the file (`strictly_the_file`):
/// a check, a page, a refused connection or another size all are, quietly.
fn open_file(
    client: &Client,
    host: Host,
    url: &str,
    offset: u64,
    expected: Option<u64>,
    cancel: &CancelToken,
) -> Result<Option<Opened>, Stop> {
    let answer = send(client, host, url, offset, None, cancel);
    // Stopped while asking: nothing is decided, and the window's download stops with the download.
    if cancel.is_cancelled() {
        return Err(Stop::Cancelled);
    }
    match answer {
        Ok(response) => Ok(strictly_the_file(response, offset, expected)),
        Err(Stop::Cancelled) => Err(Stop::Cancelled),
        Err(_) => Ok(None),
    }
}

/// The answer, if it's strictly the file (`file_answer::strictly_the_file`; no check reaches here: `hosts::checked`).
fn strictly_the_file(
    response: reqwest::blocking::Response,
    offset: u64,
    expected: Option<u64>,
) -> Option<Opened> {
    let total =
        file_answer::strictly_the_file(response.status(), response.headers(), offset, expected)
            .ok()?;
    Some(Opened {
        url: response.url().to_string(),
        name: response
            .headers()
            .get(CONTENT_DISPOSITION)
            .and_then(|value| value.to_str().ok())
            .and_then(hosts::attachment_name),
        total,
        response,
    })
}

/// Downloads a file to `part`, continuing what's already there when the host allows. MEGA's come in pieces
/// (`mega::Pieces`), and `renew` asks where the file downloads from now once its address no longer works.
#[expect(
    clippy::too_many_arguments,
    reason = "one file's download, with everything around it"
)]
fn fetch(
    client: &Client,
    host: Host,
    address: &Address,
    renew: &mut dyn FnMut() -> Result<Address, Stop>,
    file: &RemoteFile,
    part: &Path,
    mut opened: Option<reqwest::blocking::Response>,
    cancel: &CancelToken,
    meter: &mut Meter,
    log: &mut Option<File>,
    on_progress: &mut dyn FnMut(DownloadProgress),
) -> Result<(), Stop> {
    let mut offset = fs::metadata(part).map_or(0, |metadata| metadata.len());
    // A file whose size the host didn't say (0) is taken as long as what arrives, and as its answer says when it does.
    let known = file.size > 0;
    if known && offset > file.size {
        offset = 0;
    }
    if known && offset == file.size && offset > 0 {
        meter.skip(offset);
        return Ok(());
    }
    let mut url = address.url.clone();
    let mut pieces = (matches!(host, Host::Mega) && known).then(mega::Pieces::default);
    let mut renewed_at = None;
    let mut started = false;
    loop {
        let end = pieces.as_ref().map(|pieces| pieces.end(offset, file.size));
        let response = match opened.take() {
            // Already strictly the file (`strictly_the_file`).
            Some(response) => response,
            None => send(client, host, &url, offset, end, cancel)?,
        };
        if let Some(error) = hosts::status_error(host, &response) {
            let status = response.status();
            if let (Some(pieces), Some(end)) = (&mut pieces, end) {
                let quota = mega::quota_wait(status, response.headers());
                let asked = end + 1 - offset;
                if let Some(quota) = quota {
                    write_log(
                        log,
                        &format!("no quota for {asked} bytes at {offset} bytes"),
                    );
                    if pieces.refuse(asked) {
                        continue;
                    }
                    return Err(quota.into());
                }
                // An address works for a while only, which a long download outlives.
                if matches!(status, StatusCode::FORBIDDEN | StatusCode::NOT_FOUND)
                    && renewed_at != Some(offset)
                {
                    renewed_at = Some(offset);
                    url = renew()?.url;
                    continue;
                }
            }
            return Err(error.into());
        }
        // A page about an error, such as Google Drive's download limit, mustn't be saved as part of the file.
        if host.sends_attachments() && !hosts::is_attachment(response.headers()) {
            return Err(host.page_error(&Page::read(response)).into());
        }
        if offset > 0 && response.status() != StatusCode::PARTIAL_CONTENT {
            if started {
                return Err(PreviewError::Network {
                    detail: format!("{} sent the whole file instead of a piece", host.name()),
                }
                .into());
            }
            // The host sent the whole file instead.
            offset = 0;
        }
        let expected = if known {
            Some(end.map_or(file.size, |end| end + 1))
        } else {
            let whole = response.content_length().map(|length| offset + length);
            if let Some(whole) = whole {
                meter.grow(whole);
            }
            whole
        };
        if !started {
            started = true;
            if offset > 0 {
                write_log(log, &format!("continuing at {offset} bytes"));
            }
            meter.skip(offset);
            meter.start_transfer();
        }
        offset = receive(
            response,
            &address.check,
            part,
            offset,
            cancel,
            meter,
            on_progress,
        )?;
        if known && offset == file.size {
            return Ok(());
        }
        match (expected, &mut pieces) {
            (Some(expected), _) if offset != expected => {
                // What arrived is kept, so Retry continues from there.
                return Err(PreviewError::Network {
                    detail: format!(
                        "{} stopped sending after {offset} of {expected} bytes",
                        host.name()
                    ),
                }
                .into());
            }
            (_, Some(pieces)) => pieces.arrived(),
            (_, None) => return Ok(()),
        }
    }
}

/// Saves an answer's body to `part` from `offset`, decrypting MEGA's, and answers where it ends.
fn receive(
    mut response: reqwest::blocking::Response,
    check: &FileCheck,
    part: &Path,
    mut offset: u64,
    cancel: &CancelToken,
    meter: &mut Meter,
    on_progress: &mut dyn FnMut(DownloadProgress),
) -> Result<u64, Stop> {
    let mut output = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(part)
        .map_err(|error| file_error(part, &error))?;
    output
        .set_len(offset)
        .map_err(|error| file_error(part, &error))?;
    output
        .seek(SeekFrom::Start(offset))
        .map_err(|error| file_error(part, &error))?;
    let mut decryptor = match check {
        FileCheck::Mega(key) => Some(key.decryptor(offset)),
        _ => None,
    };
    let mut buffer = vec![0; BUFFER_SIZE];
    loop {
        if cancel.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        let count = response
            .read(&mut buffer)
            .map_err(|error| PreviewError::Network {
                detail: error.to_string(),
            })?;
        if count == 0 {
            break;
        }
        let data = &mut buffer[..count];
        if let Some(decryptor) = &mut decryptor {
            decryptor.apply(data);
        }
        output
            .write_all(data)
            .map_err(|error| file_error(part, &error))?;
        offset += count as u64;
        meter.add(count as u64, cancel, on_progress)?;
    }
    output.flush().map_err(|error| file_error(part, &error))?;
    Ok(offset)
}

/// Asks `host` for a file from `offset`, up to the byte `end` when given. A server that can't be reached is asked again at once, twice: a host that
/// sends requests on to its servers (archive.org) may pick another one. A check only a person can pass is
/// `PreviewError::BrowserCheck`, as for every request (`hosts::checked`).
fn send(
    client: &Client,
    host: Host,
    url: &str,
    offset: u64,
    end: Option<u64>,
    cancel: &CancelToken,
) -> Result<reqwest::blocking::Response, Stop> {
    let mut tries = 0;
    loop {
        if cancel.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        let mut request = client.get(url);
        if offset > 0 || end.is_some() {
            let end = end.map_or_else(String::new, |end| end.to_string());
            request = request.header(RANGE, format!("bytes={offset}-{end}"));
        }
        match debug_log::send(request) {
            Ok(response) => return Ok(hosts::checked(host.name(), response)?),
            Err(error) if (error.is_connect() || error.is_timeout()) && tries < CONNECT_RETRIES => {
                tries += 1;
            }
            Err(error) => return Err(hosts::network_error(error).into()),
        }
    }
}

/// Whether a downloaded file is what the host sent: MEGA's MAC, MediaFire's SHA-256 or OneDrive's SHA-1. Google Drive
/// and Dropbox files are only checked by their size.
fn check(check: &FileCheck, part: &Path, cancel: &CancelToken) -> Result<bool, Stop> {
    match check {
        FileCheck::None => Ok(true),
        FileCheck::Mega(key) => {
            let mut checker = key.mac_checker();
            read_file(part, cancel, &mut |data| checker.update(data))?;
            Ok(checker.matches())
        }
        FileCheck::Sha256(expected) => Ok(&digest::<Sha256>(part, cancel)? == expected),
        FileCheck::Sha1(expected) => Ok(&digest::<Sha1>(part, cancel)? == expected),
        FileCheck::Md5(expected) => Ok(&digest::<Md5>(part, cancel)? == expected),
    }
}

/// A file's hash, in lowercase hex.
fn digest<Hasher: Digest>(part: &Path, cancel: &CancelToken) -> Result<String, Stop> {
    let mut hasher = Hasher::new();
    read_file(part, cancel, &mut |data| hasher.update(data))?;
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Feeds a file to `consume`, a buffer at a time.
fn read_file(
    path: &Path,
    cancel: &CancelToken,
    consume: &mut dyn FnMut(&[u8]),
) -> Result<(), Stop> {
    let mut input = File::open(path).map_err(|error| file_error(path, &error))?;
    let mut buffer = vec![0; BUFFER_SIZE];
    loop {
        if cancel.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        let count = input
            .read(&mut buffer)
            .map_err(|error| file_error(path, &error))?;
        if count == 0 {
            return Ok(());
        }
        consume(&buffer[..count]);
    }
}

/// Moves a finished file to `destination`, making its folders. A different file already there is kept, and this one
/// takes the next free name ("Name (2).zip").
pub(super) fn place(part: &Path, destination: &Path) -> Result<PathBuf, DownloadError> {
    let folder = destination.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(folder).map_err(|error| DownloadError::Folder {
        path: folder.display().to_string(),
        detail: error.to_string(),
    })?;
    let destination = free_name(destination);
    fs::rename(part, &destination).map_err(|error| file_error(&destination, &error))?;
    Ok(destination)
}

/// Where a share's file goes in the download's folder: its own path, or, named by a rule (`name`), that name with the
/// file's own extension in the same subfolder.
pub(super) fn destination_of(folder: &Path, path: &Path, name: Option<&str>) -> PathBuf {
    let own = folder.join(path);
    match name {
        Some(name) => {
            let extension = path
                .extension()
                .map(|extension| format!(".{}", extension.to_string_lossy()))
                .unwrap_or_default();
            own.with_file_name(format!("{name}{extension}"))
        }
        None => own,
    }
}

fn common_share_top(paths: &[String]) -> Option<String> {
    let mut top: Option<String> = None;
    for path in paths {
        let mut parts = path.split('/').filter(|part| !part.is_empty());
        let first = parts.next()?;
        parts.next()?;
        match &top {
            None => top = Some(first.to_owned()),
            Some(known) if known.eq_ignore_ascii_case(first) => {}
            Some(_) => return None,
        }
    }
    top
}

fn renamed_share_path(path: &Path, common_top: Option<&str>, new_folder: &str) -> PathBuf {
    if let Some(top) = common_top {
        let mut components = path.components();
        if let Some(first) = components.next()
            && first
                .as_os_str()
                .to_string_lossy()
                .eq_ignore_ascii_case(top)
        {
            return Path::new(new_folder).join(components.as_path());
        }
    }
    Path::new(new_folder).join(path)
}

/// `path`, or the first of "Name (2).ext", "Name (3).ext"… that isn't taken.
pub(crate) fn free_name(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_owned();
    }
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let extension = path
        .extension()
        .map(|extension| format!(".{}", extension.to_string_lossy()))
        .unwrap_or_default();
    (2..)
        .map(|number| path.with_file_name(format!("{stem} ({number}){extension}")))
        .find(|candidate| !candidate.exists())
        .unwrap_or_else(|| path.to_owned())
}

pub(super) fn file_error(path: &Path, error: &std::io::Error) -> DownloadError {
    DownloadError::Folder {
        path: path.display().to_string(),
        detail: error.to_string(),
    }
}

/// A speed limit as the settings write it ("500K", "4.2M", "1G", "800"), in bytes per second.
pub(super) fn bytes_per_second(limit: &str) -> Option<f64> {
    let limit = limit.trim();
    let (number, multiplier) = match limit.chars().last()?.to_ascii_uppercase() {
        'K' => (&limit[..limit.len() - 1], 1024.0),
        'M' => (&limit[..limit.len() - 1], 1024.0 * 1024.0),
        'G' => (&limit[..limit.len() - 1], 1024.0 * 1024.0 * 1024.0),
        _ => (limit, 1.0),
    };
    let value: f64 = number.parse().ok()?;
    (value > 0.0).then_some(value * multiplier)
}

/// Counts what's downloaded across the share's files: the progress, the speed, the time left, and the speed limit.
pub(super) struct Meter {
    total: u64,
    done: u64,
    /// The speed limit, in bytes per second.
    rate: Option<f64>,
    /// When downloading started, and how much arrived since: what the speed limit paces.
    paced_since: Instant,
    paced_bytes: u64,
    last_report: Instant,
    bytes_since_report: u64,
    /// Every byte downloaded in this run, which `speed_window` measures the speed from.
    moved: u64,
    speed_window: RollingRate,
    speed: Option<f64>,
    files_done: u32,
    files_total: Option<u32>,
}

impl Meter {
    pub(super) fn new(total: u64, rate: Option<f64>) -> Self {
        Self {
            total,
            done: 0,
            rate,
            paced_since: Instant::now(),
            paced_bytes: 0,
            last_report: Instant::now(),
            bytes_since_report: 0,
            moved: 0,
            speed_window: RollingRate::new(),
            speed: None,
            files_done: 0,
            files_total: None,
        }
    }

    pub(super) fn set_files_total(&mut self, count: u32) {
        self.files_total = (count > 1).then_some(count);
    }

    pub(super) fn record_file_done(&mut self) {
        self.files_done = self.files_done.saturating_add(1);
    }

    /// Adds a file whose size became known once its download answered (a file read through the check window).
    pub(super) fn grow(&mut self, count: u64) {
        self.total += count;
    }

    /// Counts bytes that didn't need downloading: a file already there, or the part an earlier run fetched.
    pub(super) fn skip(&mut self, count: u64) {
        self.done += count;
    }

    /// Starts timing afresh once a file's bytes begin to arrive, so the time spent asking for its address and
    /// connecting neither lowers the speed shown nor lets the next bytes come faster than the speed limit.
    pub(super) fn start_transfer(&mut self) {
        let now = Instant::now();
        self.paced_since = now;
        self.paced_bytes = 0;
        self.last_report = now;
        self.bytes_since_report = 0;
    }

    /// Counts bytes just downloaded, waits if they came faster than the speed limit, and reports now and then.
    pub(super) fn add(
        &mut self,
        count: u64,
        cancel: &CancelToken,
        on_progress: &mut dyn FnMut(DownloadProgress),
    ) -> Result<(), Cancelled> {
        self.done += count;
        self.moved += count;
        self.paced_bytes += count;
        self.bytes_since_report += count;
        if let Some(rate) = self.rate {
            let due = Duration::from_secs_f64(self.paced_bytes as f64 / rate);
            while self.paced_since.elapsed() < due {
                if cancel.is_cancelled() {
                    return Err(Cancelled);
                }
                thread::sleep((due - self.paced_since.elapsed()).min(Duration::from_millis(100)));
            }
        }
        let elapsed = self.last_report.elapsed();
        if elapsed >= PROGRESS_INTERVAL {
            let now = Instant::now();
            // Over the last moment and a half, as network monitors measure it, so the time left doesn't jump about;
            // just the bytes since the last report until the window has enough samples.
            self.speed_window.sample(now, self.moved);
            let speed = self
                .speed_window
                .speed()
                .unwrap_or(self.bytes_since_report as f64 / elapsed.as_secs_f64());
            self.speed = Some(speed);
            self.last_report = now;
            self.bytes_since_report = 0;
            on_progress(self.progress());
        }
        Ok(())
    }

    pub(super) fn progress(&self) -> DownloadProgress {
        let left = self.total.saturating_sub(self.done);
        DownloadProgress {
            fraction: (self.total > 0).then(|| (self.done as f64 / self.total as f64).min(1.0)),
            downloaded_bytes: Some(self.done),
            total_bytes: Some(self.total),
            speed: self.speed,
            eta: self
                .speed
                .filter(|speed| *speed > 0.0)
                .map(|speed| (left as f64 / speed).round() as u64),
            files_done: self.files_total.and(Some(self.files_done)),
            files_total: self.files_total,
            ..DownloadProgress::at(DownloadStage::Downloading)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_speed_limits() {
        assert_eq!(bytes_per_second("500K"), Some(512_000.0));
        assert_eq!(bytes_per_second("2M"), Some(2_097_152.0));
        assert_eq!(bytes_per_second("1.5k"), Some(1536.0));
        assert_eq!(bytes_per_second("800"), Some(800.0));
        assert_eq!(bytes_per_second("fast"), None);
        assert_eq!(bytes_per_second("0"), None);
    }

    #[test]
    fn takes_the_files_picked_by_their_path() {
        let paths: Vec<String> = ["Pack/a.zip", "Pack/Sub/b.zip", "Pack/a.zip", "Pack/c.txt"]
            .map(str::to_owned)
            .to_vec();
        let picked = |paths: &[&str]| {
            paths
                .iter()
                .map(|path| (*path).to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            taken_files(&paths, None),
            Taken {
                indexes: vec![0, 1, 2, 3],
                gone: Vec::new()
            },
            "the whole folder"
        );
        assert_eq!(
            taken_files(&paths, Some(&picked(&["Pack/c.txt", "Pack/Sub/b.zip"]))),
            Taken {
                indexes: vec![1, 3],
                gone: Vec::new()
            },
            "each keeps its place in the share, in the share's order"
        );
        assert_eq!(
            taken_files(&paths, Some(&picked(&["Pack/a.zip"]))).indexes,
            [0, 2],
            "two files with one path go together"
        );
        assert_eq!(
            taken_files(&paths, Some(&picked(&["Pack/c.txt", "Pack/Old/d.zip"]))),
            Taken {
                indexes: vec![3],
                gone: vec!["Pack/Old/d.zip".to_owned()]
            },
            "a file no longer there"
        );
        assert_eq!(
            taken_files(&paths, Some(&picked(&["Pack/Old/d.zip"]))),
            Taken {
                indexes: Vec::new(),
                gone: vec!["Pack/Old/d.zip".to_owned()]
            },
            "none left: never the whole folder instead"
        );
    }

    #[test]
    fn a_taken_name_gets_a_number() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("Pack.zip");
        assert_eq!(free_name(&path), path);
        fs::write(&path, "one").unwrap();
        assert_eq!(free_name(&path), folder.path().join("Pack (2).zip"));
        fs::write(folder.path().join("Pack (2).zip"), "two").unwrap();
        assert_eq!(free_name(&path), folder.path().join("Pack (3).zip"));
    }

    #[test]
    fn names_a_file_as_a_rule_says_keeping_its_extension() {
        let folder = Path::new(r"D:\Files");
        let path = Path::new("SomefileRJ123456.rar");
        assert_eq!(destination_of(folder, path, None), folder.join(path));
        assert_eq!(
            destination_of(folder, path, Some("RJ123456")),
            folder.join("RJ123456.rar")
        );
        assert_eq!(
            destination_of(folder, Path::new("README"), Some("Notes")),
            folder.join("Notes"),
            "a file without an extension"
        );
    }

    #[test]
    fn places_a_file_in_its_folder() {
        let folder = tempfile::tempdir().unwrap();
        let part = super::super::runner::part_path(folder.path(), "0");
        fs::write(&part, "data").unwrap();
        let destination = folder.path().join("Shared").join("Sub").join("a.txt");
        assert_eq!(place(&part, &destination).unwrap(), destination);
        assert_eq!(fs::read_to_string(&destination).unwrap(), "data");
        assert!(!part.exists());

        // Legacy `0.part` migrates cleanly to `0.tsundoku.part`, and strip_part_suffix cleans check-window names.
        let legacy = folder.path().join("legacy.part");
        let current = folder.path().join("legacy.tsundoku.part");
        fs::write(&legacy, "resumed").unwrap();
        super::super::runner::migrate_legacy_part(&legacy, &current);
        assert!(!legacy.exists());
        assert_eq!(fs::read_to_string(&current).unwrap(), "resumed");
        assert_eq!(
            super::super::runner::strip_part_suffix("Archive.zip.tsundoku.part"),
            "Archive.zip"
        );
    }

    #[test]
    fn checks_a_sha256_and_a_sha1() {
        let folder = tempfile::tempdir().unwrap();
        let part = folder.path().join("0.part");
        fs::write(&part, "abc").unwrap();
        let right = FileCheck::Sha256(
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".to_owned(),
        );
        let wrong = FileCheck::Sha256("00".repeat(32));
        let cancel = CancelToken::new();
        assert!(matches!(check(&right, &part, &cancel), Ok(true)));
        assert!(matches!(check(&wrong, &part, &cancel), Ok(false)));
        assert!(matches!(check(&FileCheck::None, &part, &cancel), Ok(true)));
        let sha1 = FileCheck::Sha1("a9993e364706816aba3e25717850c26c9cd0d89d".to_owned());
        assert!(matches!(check(&sha1, &part, &cancel), Ok(true)));
        let wrong_sha1 = FileCheck::Sha1("00".repeat(20));
        assert!(matches!(check(&wrong_sha1, &part, &cancel), Ok(false)));
        let md5 = FileCheck::Md5("900150983cd24fb0d6963f7d28e17f72".to_owned());
        assert!(matches!(check(&md5, &part, &cancel), Ok(true)));
        assert!(matches!(
            check(&FileCheck::Md5("00".repeat(16)), &part, &cancel),
            Ok(false)
        ));
    }

    #[test]
    fn a_file_behind_a_check_is_left_for_later_when_it_has_a_page_to_open() {
        use crate::hosts::FileSource;
        let check = || {
            Stop::Failed(DownloadError::YtDlp {
                error: PreviewError::BrowserCheck {
                    site: "MediaFire".to_owned(),
                },
            })
        };
        let file = |source| RemoteFile {
            path: PathBuf::from("a.zip"),
            size: 1,
            source,
        };
        let share = |files: Vec<RemoteFile>| hosts::Share {
            host: Host::MediaFire,
            id: "folder".to_owned(),
            url: "https://www.mediafire.com/folder/folder".to_owned(),
            title: "Folder".to_owned(),
            upload_date: None,
            files,
        };
        let mediafire = || {
            file(FileSource::MediaFire(hosts::mediafire::MediaFireFile {
                quick_key: "abc123".to_owned(),
                sha256: None,
                md5: None,
                direct: None,
            }))
        };
        let folder = share(vec![mediafire(), mediafire()]);
        let page = || CheckPage::for_file(&folder, &folder.files[0]);
        assert!(matches!(
            behind_check(check(), page()),
            Ok(page) if page.url == "https://www.mediafire.com/file/abc123"
        ));
        let dropbox = || {
            file(FileSource::Dropbox(hosts::dropbox::DropboxFile {
                url: "https://www.dropbox.com/scl/fi/a/a.zip?dl=1".to_owned(),
            }))
        };
        let dropbox_folder = share(vec![dropbox(), dropbox()]);
        assert!(
            matches!(
                behind_check(
                    check(),
                    CheckPage::for_file(&dropbox_folder, &dropbox_folder.files[0])
                ),
                Err(Stop::Failed(_))
            ),
            "a folder's file with no page a person could open: it fails"
        );
        assert!(matches!(
            behind_check(Stop::Failed(DownloadError::NoFile), page()),
            Err(Stop::Failed(DownloadError::NoFile))
        ));
    }

    #[test]
    fn keeps_an_address_the_window_gave_only_when_it_answers_strictly_with_the_file() {
        use hosts::test_server::{Reply, TestServer};
        let server = TestServer::start(|request| match request.path.as_str() {
            "/file" => Reply::new(200, "12345")
                .with("Content-Type", "application/zip")
                .with(
                    "Content-Disposition",
                    "attachment; filename=\"Pack v2.zip\"",
                ),
            "/part" if request.header("range") == Some("bytes=2-") => {
                Reply::new(206, "345").with("Content-Range", "bytes 2-4/5")
            }
            "/part" => Reply::new(200, "12345"),
            "/page" => Reply::new(200, "<html>Download</html>")
                .with("Content-Type", "text/html; charset=utf-8"),
            "/check" => Reply::new(403, "<title>Just a moment...</title>"),
            "/busy" => Reply::new(503, "one download at a time"),
            _ => Reply::new(404, "Not found"),
        });
        let client = hosts::tsundoku_client().unwrap();
        let cancel = CancelToken::new();
        let open = |path: &str, offset: u64, expected: Option<u64>| match open_file(
            &client,
            Host::MediaFire,
            &server.url(path),
            offset,
            expected,
            &cancel,
        ) {
            Ok(opened) => opened,
            Err(_) => panic!("only a stop ends it"),
        };

        let mut file = open("/file", 0, Some(5)).expect("the file");
        assert_eq!((file.total, file.name.as_deref()), (5, Some("Pack v2.zip")));
        let mut body = String::new();
        file.response.read_to_string(&mut body).unwrap();
        assert_eq!(body, "12345", "its first request's answer is the download");
        assert!(
            open("/file", 0, None).is_some(),
            "the window didn't know its size"
        );
        assert!(open("/file", 0, Some(6)).is_none(), "another size");
        assert_eq!(open("/part", 2, Some(5)).map(|part| part.total), Some(5));
        for path in ["/page", "/check", "/busy", "/gone"] {
            assert!(open(path, 0, None).is_none(), "{path}");
        }
        let closed = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        assert!(
            matches!(
                open_file(
                    &client,
                    Host::MediaFire,
                    &format!("http://{closed}/file"),
                    0,
                    None,
                    &cancel
                ),
                Ok(None)
            ),
            "a refused connection"
        );
    }

    #[test]
    fn continues_a_part_file_and_waits_for_megas_quota() {
        use hosts::mediafire::MediaFireFile;
        use hosts::test_server::{Reply, TestServer};
        let server = TestServer::start(|request| match request.path.as_str() {
            "/file" if request.header("range") == Some("bytes=2-") => {
                Reply::new(206, "345").with("Content-Range", "bytes 2-4/5")
            }
            "/file" => Reply::new(200, "12345"),
            "/quota" => Reply::new(509, "").with("X-MEGA-Time-Left", "600"),
            "/quota-untimed" => Reply::new(509, ""),
            _ => Reply::new(404, "Not found"),
        });
        let client = hosts::tsundoku_client().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let part = folder.path().join("0.part");
        let file = RemoteFile {
            path: PathBuf::from("a.zip"),
            size: 5,
            source: FileSource::MediaFire(MediaFireFile {
                quick_key: "abc123".to_owned(),
                sha256: None,
                md5: None,
                direct: None,
            }),
        };
        let fetch_from = |host: Host, path: &str| {
            let address = Address {
                url: server.url(path),
                check: FileCheck::None,
            };
            fetch(
                &client,
                host,
                &address,
                &mut || panic!("its address works"),
                &file,
                &part,
                None,
                &CancelToken::new(),
                &mut Meter::new(5, None),
                &mut None,
                &mut |_| {},
            )
        };

        fs::write(&part, "12").unwrap();
        assert!(fetch_from(Host::MediaFire, "/file").is_ok());
        assert_eq!(
            fs::read_to_string(&part).unwrap(),
            "12345",
            "it went on from what an earlier run left"
        );

        fs::remove_file(&part).unwrap();
        let error = |host: Host, path: &str| match fetch_from(host, path) {
            Err(Stop::Failed(DownloadError::YtDlp { error })) => error,
            _ => panic!("{path} fails"),
        };
        assert_eq!(
            error(Host::Mega, "/quota"),
            PreviewError::WaitBetweenDownloads {
                site: "MEGA".to_owned(),
                seconds: 600
            }
        );
        assert!(matches!(
            error(Host::Mega, "/quota-untimed"),
            PreviewError::WaitBetweenDownloads { .. }
        ));
        assert!(
            matches!(
                error(Host::MediaFire, "/quota"),
                PreviewError::LimitReached { .. }
            ),
            "only MEGA's own answer says how long"
        );
    }

    #[test]
    fn fetches_megas_file_in_pieces_as_its_quota_allows() {
        use hosts::test_server::{Reply, TestServer};
        use std::sync::atomic::{AtomicU64, Ordering};
        use std::sync::{Arc, Mutex};
        const MIB: usize = 1024 * 1024;
        let content: Arc<Vec<u8>> = Arc::new((0..50 * MIB).map(|at| (at / 7) as u8).collect());
        let quota = Arc::new(AtomicU64::new(42 * MIB as u64 + 5));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let server = {
            let (content, quota, asked) = (content.clone(), quota.clone(), asked.clone());
            TestServer::start(move |request| {
                let range = request.header("range").expect("only ever a piece");
                let (start, end) = range["bytes=".len()..].split_once('-').unwrap();
                let (start, end): (usize, usize) = (start.parse().unwrap(), end.parse().unwrap());
                // The first address works for the first piece only.
                if request.path == "/old" && start > 0 {
                    return Reply::new(403, "");
                }
                let length = end + 1 - start;
                let left = quota.load(Ordering::SeqCst);
                asked
                    .lock()
                    .unwrap()
                    .push((start / MIB, length / MIB, length as u64 <= left));
                if length as u64 > left {
                    return Reply::new(509, "");
                }
                quota.store(left - length as u64, Ordering::SeqCst);
                Reply::new(206, &content[start..=end]).with(
                    "Content-Range",
                    format!("bytes {start}-{end}/{}", content.len()),
                )
            })
        };
        let client = hosts::tsundoku_client().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let part = folder.path().join("0.part");
        let file = RemoteFile {
            path: PathBuf::from("a.zip"),
            size: content.len() as u64,
            source: FileSource::Dropbox(hosts::dropbox::DropboxFile { url: String::new() }),
        };
        let address = |path: &str| Address {
            url: server.url(path),
            check: FileCheck::None,
        };
        let mut renewals = 0;
        let mut run = |path: &str| {
            fetch(
                &client,
                Host::Mega,
                &address(path),
                &mut || {
                    renewals += 1;
                    Ok(address("/new"))
                },
                &file,
                &part,
                None,
                &CancelToken::new(),
                &mut Meter::new(file.size, None),
                &mut None,
                &mut |_| {},
            )
        };

        assert!(matches!(
            run("/old"),
            Err(Stop::Failed(DownloadError::YtDlp {
                error: PreviewError::WaitBetweenDownloads { .. }
            }))
        ));
        assert_eq!(
            fs::metadata(&part).unwrap().len(),
            42 * MIB as u64,
            "what the quota covered is kept"
        );
        assert_eq!(
            std::mem::take(&mut *asked.lock().unwrap()),
            [
                (0, 16, true),
                (16, 32, false),
                (16, 16, true),
                (32, 16, false),
                (32, 8, true),
                (40, 8, false),
                (40, 4, false),
                (40, 2, true),
                (42, 2, false),
                (42, 1, false),
            ]
        );

        quota.store(100 * MIB as u64, Ordering::SeqCst);
        assert!(run("/new").is_ok());
        assert_eq!(
            *asked.lock().unwrap(),
            [(42, 8, true)],
            "it went on from there"
        );
        assert!(fs::read(&part).unwrap() == *content, "the whole file");
        assert_eq!(
            renewals, 1,
            "a new address once the first one stopped working"
        );
    }

    #[test]
    fn reports_progress_across_files() {
        let mut meter = Meter::new(1000, None);
        meter.skip(250);
        let progress = meter.progress();
        assert_eq!(progress.stage, DownloadStage::Downloading);
        assert_eq!(progress.fraction, Some(0.25));
        assert_eq!(progress.downloaded_bytes, Some(250));
        assert_eq!(progress.total_bytes, Some(1000));
        assert_eq!(progress.eta, None, "no speed yet");
    }

    #[test]
    fn waits_out_a_countdown_showing_the_seconds_left() {
        let mut shown = Vec::new();
        let started = Instant::now();
        let waited = wait_out(
            Duration::from_millis(1_200),
            &CancelToken::new(),
            &mut |progress| shown.push((progress.stage, progress.eta)),
        );
        assert!(waited.is_ok());
        assert!(started.elapsed() >= Duration::from_millis(1_200));
        assert_eq!(
            shown,
            [
                (DownloadStage::Countdown, Some(2)),
                (DownloadStage::Countdown, Some(1))
            ]
        );

        let cancel = CancelToken::new();
        cancel.cancel();
        assert!(matches!(
            wait_out(Duration::from_secs(60), &cancel, &mut |_| {}),
            Err(Stop::Cancelled)
        ));
    }
}

/// Live checks against OneDrive, run by hand when its API changes: `cargo test -p tsundoku-core --lib onedrive_live --
/// --ignored --nocapture --test-threads 1`, with `ONEDRIVE_LINKS` (separated by spaces) to read other links. They need the
/// network, and the links are public ones that may go away.
#[cfg(test)]
mod onedrive_live {
    use super::*;

    const LINKS: [&str; 3] = [
        "https://1drv.ms/b/s!AhuEg_0yZD86hcpcvhSwRyDwk1Ru0Q?e=4BvzLn",
        "https://1drv.ms/f/s!AhIXJn_J-blW00SqrairNetmeVu4",
        "https://1drv.ms/f/c/2d90e71fb9eb254f/EnMm8c2mP_FPv6lwt1jy01YB6bQhoPQ25vtzAhycYisERw?e=DiI2Ab",
    ];

    #[test]
    #[ignore = "needs the network"]
    fn onedrive_live_reads_each_link() {
        for link in std::env::var("ONEDRIVE_LINKS")
            .map(|links| {
                links
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_else(|_| LINKS.map(str::to_owned).to_vec())
        {
            match hosts::read(&link, None, &CancelToken::new()) {
                Ok(share) => {
                    println!(
                        "{link}\n  id {} · {:?} · {} files · {} bytes",
                        share.id,
                        share.title,
                        share.files.len(),
                        share.total_bytes()
                    );
                    let nested = share
                        .files
                        .iter()
                        .filter(|file| file.path.components().count() > 2)
                        .count();
                    println!("  in subfolders: {nested}");
                    for file in share.files.iter().take(6) {
                        println!("  {} ({} bytes)", file.path.display(), file.size);
                    }
                }
                Err(error) => println!("{link}\n  failed: {error:?}"),
            }
        }
    }

    #[test]
    #[ignore = "needs the network"]
    fn onedrive_live_downloads_a_folders_file() {
        // A shared folder of 331 images, listed over two pages.
        let link = "https://1drv.ms/f/s!AittnGm6vRKLwiL55f7f0xdpuD9_";
        let client = hosts::client_for(Host::OneDrive).unwrap();
        let share = hosts::read(link, None, &CancelToken::new()).unwrap();
        let file = &share.files[0];
        let address = file.source.address(&client, &CancelToken::new()).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let part = folder.path().join("0.part");
        let mut meter = Meter::new(file.size, None);
        fetch(
            &client,
            Host::OneDrive,
            &address,
            &mut || Ok(file.source.address(&client, &CancelToken::new())?),
            file,
            &part,
            None,
            &CancelToken::new(),
            &mut meter,
            &mut None,
            &mut |_| {},
        )
        .ok()
        .unwrap();
        println!(
            "{} · {} bytes · checked: {}",
            file.path.display(),
            fs::metadata(&part).unwrap().len(),
            matches!(check(&address.check, &part, &CancelToken::new()), Ok(true))
        );
    }

    #[test]
    #[ignore = "needs the network"]
    fn onedrive_live_downloads_a_file() {
        let folder = tempfile::tempdir().unwrap();
        let job = JobSpec {
            id: 1,
            url: LINKS[0].to_owned(),
            preset: None,
            folder: folder.path().join("OneDrive"),
            temp_folder: folder.path().join("OneDrive").join(".tsundoku-1"),
            log_path: folder.path().join("1.log"),
            overwrite: false,
            yt_dlp: None,
            ffmpeg: None,
            deno: None,
            caches: None,
            rate_limit: None,
            cookies: None,
            post: None,
            files: Some(crate::metadata::FileContents { count: 1, bytes: 0 }),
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
        let outcome = run(&job, &CancelToken::new(), &mut |_| {});
        println!("{outcome:?}");
        println!("{}", fs::read_to_string(&job.log_path).unwrap_or_default());
        let JobOutcome::Finished { files, .. } = outcome else {
            panic!("didn't finish");
        };
        for file in files {
            println!(
                "{} · {} bytes",
                file.display(),
                fs::metadata(&file).unwrap().len()
            );
        }
    }
}

/// Live checks against any file host, run by hand: `HOST_LINKS="<link> <link>…" cargo test -p tsundoku-core --lib
/// host_live -- --ignored --nocapture --test-threads 1` reads each link, `HOST_DOWNLOAD=<link>` downloads one into a
/// temporary folder, and `HOST_DOWNLOAD_PICKED="<link>|<path>|<path>…"` downloads only those files of a shared folder
/// (their paths as `hosts::shared_path` gives them). `HOST_PASSWORD` opens links that need one. They need the network.
#[cfg(test)]
mod host_live {
    use super::*;
    use crate::passwords::Password;

    /// The password `HOST_PASSWORD` gives, for links that need one.
    fn password() -> Option<Password> {
        std::env::var("HOST_PASSWORD").ok().and_then(Password::new)
    }

    #[test]
    #[ignore = "needs the network"]
    fn host_live_reads_each_link() {
        let links = std::env::var("HOST_LINKS").unwrap_or_default();
        for link in links.split_whitespace() {
            match hosts::read(link, password().as_ref(), &CancelToken::new()) {
                Ok(share) => {
                    let nested = share
                        .files
                        .iter()
                        .filter(|file| file.path.components().count() > 2)
                        .count();
                    println!(
                        "{link}\n  {:?} · id {} · {:?} · {:?} · {} files ({nested} in subfolders) · {} bytes",
                        share.host,
                        share.id,
                        share.title,
                        share.upload_date,
                        share.files.len(),
                        share.total_bytes()
                    );
                    for file in share.files.iter().take(4) {
                        println!("  {} ({} bytes)", file.path.display(), file.size);
                    }
                }
                Err(error) => println!("{link}\n  failed: {error:?}"),
            }
        }
    }

    /// `HOST_DOWNLOAD_ONE="<link> <file name>"` downloads only that file of a share, with its check.
    #[test]
    #[ignore = "needs the network"]
    fn host_live_downloads_one_file() {
        let Ok(spec) = std::env::var("HOST_DOWNLOAD_ONE") else {
            return;
        };
        let (link, name) = spec.split_once(' ').unwrap();
        let cancel = CancelToken::new();
        let share = hosts::read(link, password().as_ref(), &cancel).unwrap();
        let file = share
            .files
            .iter()
            .find(|file| file.path.ends_with(name))
            .expect("the share has that file");
        let client = hosts::client_for(share.host).unwrap();
        let address = file.source.address(&client, &cancel).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let part = folder.path().join("0.part");
        let mut meter = Meter::new(file.size, None);
        let fetched = fetch(
            &client,
            share.host,
            &address,
            &mut || Ok(file.source.address(&client, &CancelToken::new())?),
            file,
            &part,
            None,
            &cancel,
            &mut meter,
            &mut None,
            &mut |_| {},
        );
        assert!(fetched.is_ok(), "the download failed");
        println!(
            "saved {} · {} bytes · checked: {}",
            file.path.display(),
            fs::metadata(&part).unwrap().len(),
            matches!(check(&address.check, &part, &cancel), Ok(true))
        );
    }

    #[test]
    #[ignore = "needs the network"]
    fn host_live_downloads_a_link() {
        let Ok(link) = std::env::var("HOST_DOWNLOAD") else {
            return;
        };
        download_live(link, None);
    }

    #[test]
    #[ignore = "needs the network"]
    fn host_live_downloads_the_files_picked() {
        let Ok(spec) = std::env::var("HOST_DOWNLOAD_PICKED") else {
            return;
        };
        let mut parts = spec.split('|').map(str::to_owned);
        let link = parts.next().unwrap();
        download_live(link, Some(parts.collect()));
    }

    fn download_live(link: String, picked_files: Option<Vec<String>>) {
        let folder = tempfile::tempdir().unwrap();
        let job = JobSpec {
            id: 1,
            url: link,
            preset: None,
            folder: folder.path().join("Host"),
            temp_folder: folder.path().join("Host").join(".tsundoku-1"),
            log_path: folder.path().join("1.log"),
            overwrite: false,
            yt_dlp: None,
            ffmpeg: None,
            deno: None,
            caches: None,
            rate_limit: None,
            cookies: None,
            post: None,
            files: Some(crate::metadata::FileContents { count: 1, bytes: 0 }),
            files_pause: None,
            picked_files,
            shared_file_name: None,
            custom_name: None,
            caught_links: Vec::new(),
            window_offer: None,
            direct: None,
            unpack: None,
            unpack_only: None,
            password: password(),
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
        let outcome = run(&job, &CancelToken::new(), &mut |_| {});
        println!("{}", fs::read_to_string(&job.log_path).unwrap_or_default());
        match outcome {
            JobOutcome::Finished { files, shared, .. } => {
                for (file, path) in files.iter().zip(shared) {
                    println!(
                        "saved {path} as {} · {} bytes",
                        file.display(),
                        fs::metadata(file).unwrap().len()
                    );
                }
            }
            other => println!("{other:?}"),
        }
    }
}
