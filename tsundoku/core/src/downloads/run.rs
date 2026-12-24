//! The current run: the downloads started since the queue and the torrents last went from idle to busy, until each has
//! ended. Its overall progress fills Tsundoku's taskbar button, and the tray icon's tooltip sums it up. A torrent counts
//! as a download: waiting in line, running (checking or downloading), done once its files are complete (seeding or
//! finished), failed once it needs attention after it started. Paused and seeding items aren't downloading: the run
//! leaves them out, and the tooltip counts them apart.

use std::collections::BTreeMap;

use super::{DownloadProgress, DownloadStage, Hold, QueueItem, QueueState};
use crate::torrents::{Torrent, TorrentProgress, TorrentState};

/// yt-dlp reports a fraction for each file it downloads. A video downloaded as two files (its video, then its audio)
/// counts its video file as this much of the whole, and its audio as the rest.
const VIDEO_SHARE: f64 = 0.9;

/// The downloads of the current run. Follows the queue's items and progress; empty while there's no run.
#[derive(Debug, Default)]
pub struct QueueRun {
    members: BTreeMap<i64, Member>,
    /// The torrents in the run, by their own IDs.
    torrents: BTreeMap<i64, Member>,
    /// How many torrents seed now, in the run or not.
    seeding: usize,
    /// How many downloads are paused now, apart from the run.
    paused_downloads: usize,
    /// How many torrents are paused now, apart from the run.
    paused_torrents: usize,
}

#[derive(Debug)]
struct Member {
    state: QueueState,
    /// Its video's title, for the notification when it fails.
    title: String,
    /// Its size in bytes, when known as a whole: a file host's link from the start, a single file once it downloads,
    /// and any download once done.
    size: Option<u64>,
    /// How much of it is downloaded, from 0 to 1, once known.
    fraction: Option<f64>,
    /// Its video came as a file of its own, so its audio file is the last part of it.
    split: bool,
    /// It waits for a person to open a check (`Hold::BrowserCheck`), which may take any time: the run doesn't wait.
    waits_for_check: bool,
}

impl Member {
    fn new(item: &QueueItem) -> Self {
        Self {
            state: item.state,
            title: item.video.title.clone(),
            size: item.video.picked_contents().map(|files| files.bytes),
            fraction: None,
            split: false,
            waits_for_check: check_site(item).is_some(),
        }
    }

    fn follow(&mut self, item: &QueueItem) {
        self.state = item.state;
        self.waits_for_check = check_site(item).is_some();
        if item.state == QueueState::Done {
            self.fraction = Some(1.0);
            self.size = item
                .result
                .as_ref()
                .and_then(|result| result.file_size)
                .and_then(|size| u64::try_from(size).ok())
                .or(self.size);
        }
    }

    fn progress(&mut self, progress: &DownloadProgress) {
        let Some(fraction) = progress.fraction else {
            return;
        };
        match progress.stage {
            DownloadStage::DownloadingVideo => {
                self.split = true;
                self.size = None;
                self.fraction = Some(fraction * VIDEO_SHARE);
            }
            DownloadStage::DownloadingAudio if self.split => {
                self.fraction = Some(VIDEO_SHARE + fraction * (1.0 - VIDEO_SHARE));
            }
            DownloadStage::DownloadingAudio | DownloadStage::Downloading => {
                self.fraction = Some(fraction);
                self.size = self.size.or(progress.total_bytes);
            }
            // Starting, and what follows a download (merging, converting, a file host checking a file), keep the
            // fraction it reached.
            _ => {}
        }
    }

    /// Ended: done, or failed and not retried yet. One waiting for a person to open a check is set aside too, so the
    /// run can end without it; it joins the next run once the check is passed.
    fn has_ended(&self) -> bool {
        matches!(self.state, QueueState::Done | QueueState::Failed) || self.waits_for_check
    }

    /// How much of it is over, from 0 to 1, and whether that's known: an ended download is all over, one waiting or
    /// starting hasn't begun.
    fn share_done(&self) -> (f64, bool) {
        if self.has_ended() {
            (1.0, true)
        } else {
            (self.fraction.unwrap_or(0.0), self.fraction.is_some())
        }
    }
}

impl Member {
    fn of_torrent(torrent: &Torrent, state: QueueState) -> Self {
        let mut member = Self {
            state,
            title: torrent
                .name
                .clone()
                .or_else(|| torrent.info_hash.clone())
                .unwrap_or_default(),
            size: None,
            fraction: None,
            split: false,
            waits_for_check: false,
        };
        if let Some(progress) = &torrent.progress {
            member.torrent_progress(progress);
        }
        member
    }

    fn torrent_progress(&mut self, progress: &TorrentProgress) {
        self.size = Some(progress.wanted);
        if progress.wanted > 0 {
            self.fraction = Some(progress.done as f64 / progress.wanted as f64);
        }
    }
}

/// A torrent's place in a run, as a download's state: `None` for one that hasn't started.
fn run_state(torrent: &Torrent) -> Option<QueueState> {
    match torrent.state {
        TorrentState::Waiting => Some(QueueState::Waiting),
        // Moving into its folder: done once its files are there.
        TorrentState::Checking | TorrentState::Downloading | TorrentState::Moving => {
            Some(QueueState::Running)
        }
        // Its files gone by hand once complete: done all the same.
        TorrentState::Seeding | TorrentState::Finished | TorrentState::FilesMissing => {
            Some(QueueState::Done)
        }
        TorrentState::NeedsAttention if torrent.download_folder.is_some() => {
            Some(QueueState::Failed)
        }
        TorrentState::Stopped
        | TorrentState::GettingFileList
        | TorrentState::Ready
        | TorrentState::NeedsAttention => None,
    }
}

impl QueueRun {
    /// Follows the queue's items. A download waiting or running joins the run (a new one if there was none), so do
    /// those added or resumed meanwhile. One removed from the queue or paused leaves it, unless it was done (Clear
    /// Finished). The run ends once none of its downloads is waiting (unless for a check) or running. Answers what
    /// happened, for the notifications: downloads that failed or wait for a check, and the run ending.
    pub fn update(&mut self, items: &[QueueItem]) -> Vec<RunEvent> {
        let mut events = Vec::new();
        self.paused_downloads = items
            .iter()
            .filter(|item| item.state == QueueState::Stopped)
            .count();
        self.members.retain(|id, member| {
            member.state == QueueState::Done
                || items
                    .iter()
                    .any(|item| item.id == *id && item.state != QueueState::Stopped)
        });
        for item in items {
            match self.members.get_mut(&item.id) {
                Some(member) => {
                    if item.state == QueueState::Failed && member.state != QueueState::Failed {
                        events.push(RunEvent::Failed {
                            title: member.title.clone(),
                        });
                    }
                    if let Some(site) = check_site(item)
                        && !member.waits_for_check
                    {
                        events.push(RunEvent::NeedsCheck {
                            title: member.title.clone(),
                            site: site.to_owned(),
                        });
                    }
                    member.follow(item);
                }
                None if matches!(item.state, QueueState::Waiting | QueueState::Running) => {
                    let mut member = Member::new(item);
                    if let Some(progress) = &item.progress {
                        member.progress(progress);
                    }
                    self.members.insert(item.id, member);
                }
                None => {}
            }
        }
        self.end_if_over(&mut events);
        events
    }

    /// Follows the torrents, as `update` does the queue's items: one started joins the run, one removed leaves it
    /// unless it finished, and one that needs attention once started has failed.
    pub fn update_torrents(&mut self, torrents: &[Torrent]) -> Vec<RunEvent> {
        let mut events = Vec::new();
        self.seeding = torrents
            .iter()
            .filter(|torrent| torrent.state == TorrentState::Seeding)
            .count();
        self.paused_torrents = torrents
            .iter()
            .filter(|torrent| torrent.state == TorrentState::Stopped)
            .count();
        self.torrents.retain(|id, member| {
            member.state == QueueState::Done
                || torrents
                    .iter()
                    .any(|torrent| torrent.id == *id && run_state(torrent).is_some())
        });
        for torrent in torrents {
            let Some(state) = run_state(torrent) else {
                continue;
            };
            match self.torrents.get_mut(&torrent.id) {
                Some(member) => {
                    if state == QueueState::Failed && member.state != QueueState::Failed {
                        events.push(RunEvent::Failed {
                            title: member.title.clone(),
                        });
                    }
                    member.state = state;
                    if let Some(progress) = &torrent.progress {
                        member.torrent_progress(progress);
                    }
                }
                None if matches!(state, QueueState::Waiting | QueueState::Running) => {
                    self.torrents
                        .insert(torrent.id, Member::of_torrent(torrent, state));
                }
                None => {}
            }
        }
        self.end_if_over(&mut events);
        events
    }

    /// The torrents downloading's progress.
    pub fn torrent_progress(&mut self, progress: &[TorrentProgress]) {
        for each in progress {
            if let Some(member) = self.torrents.get_mut(&each.id) {
                member.torrent_progress(each);
            }
        }
    }

    /// Every download and torrent in the run.
    fn all(&self) -> impl Iterator<Item = &Member> {
        self.members.values().chain(self.torrents.values())
    }

    /// Ends the run once every one of its downloads and torrents has ended.
    fn end_if_over(&mut self, events: &mut Vec<RunEvent>) {
        let over = {
            let mut all = self.all().peekable();
            all.peek().is_some() && all.all(Member::has_ended)
        };
        if over {
            let summary = self.summary();
            events.push(RunEvent::Ended {
                finished: summary.done,
                failed: summary.failed,
            });
            self.members.clear();
            self.torrents.clear();
        }
    }

    /// A running download's progress.
    pub fn progress(&mut self, id: i64, progress: &DownloadProgress) {
        if let Some(member) = self.members.get_mut(&id) {
            member.progress(progress);
        }
    }

    pub fn summary(&self) -> RunSummary {
        let count = |state: QueueState| self.all().filter(|member| member.state == state).count();
        RunSummary {
            downloading: count(QueueState::Running),
            waiting: count(QueueState::Waiting),
            stopped: self.paused_downloads + self.paused_torrents,
            failed: count(QueueState::Failed),
            done: count(QueueState::Done),
            percent: self.overall().map(|done| (done * 100.0).floor() as u64),
            seeding: self.seeding,
        }
    }

    /// How much of the run is over, from 0 to 1: by bytes when every download's size is known, otherwise the average
    /// of each one's share. `None` until something is known.
    fn overall(&self) -> Option<f64> {
        let shares: Vec<(f64, bool, Option<u64>)> = self
            .all()
            .map(|member| {
                let (share, known) = member.share_done();
                (share, known, member.size)
            })
            .collect();
        if !shares.iter().any(|(_, known, _)| *known) {
            return None;
        }
        let sizes: Option<Vec<u64>> = shares.iter().map(|(_, _, size)| *size).collect();
        let total_size: u64 = sizes.iter().flatten().sum();
        match sizes {
            Some(sizes) if total_size > 0 => Some(
                shares
                    .iter()
                    .zip(sizes)
                    .map(|((share, _, _), size)| share * size as f64)
                    .sum::<f64>()
                    / total_size as f64,
            ),
            _ => Some(shares.iter().map(|(share, _, _)| share).sum::<f64>() / shares.len() as f64),
        }
    }
}

/// Where the run stands: how many of its downloads are in each state, and how much of it is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RunSummary {
    pub downloading: usize,
    pub waiting: usize,
    /// Paused downloads and torrents, apart from the run: excluded from taskbar progress and `%`, shown in the tooltip.
    pub stopped: usize,
    pub failed: usize,
    pub done: usize,
    /// From 0 to 100; `None` while nothing is known, such as while every download is still starting.
    pub percent: Option<u64>,
    /// The torrents seeding, apart from the run: the taskbar leaves them out, the tooltip counts them.
    pub seeding: usize,
}

/// What Tsundoku's taskbar button shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskbarProgress {
    /// No run: no bar.
    Hidden,
    /// A bar moving across, while nothing's size is known yet.
    Indeterminate,
    Normal(u64),
    /// Red: a download failed.
    Failed(u64),
}

impl RunSummary {
    pub fn taskbar(&self) -> TaskbarProgress {
        let percent = self.percent.unwrap_or(0);
        if self.downloading + self.waiting == 0 {
            TaskbarProgress::Hidden
        } else if self.failed > 0 {
            TaskbarProgress::Failed(percent)
        } else if self.percent.is_none() {
            TaskbarProgress::Indeterminate
        } else {
            TaskbarProgress::Normal(percent)
        }
    }

    /// The tray icon's tooltip, such as "3 downloading · 45% · 1 failed · 2 seeding", leaving out what's zero. `None`
    /// with no run, nothing paused and nothing seeding, for the app's name.
    pub fn tooltip(&self) -> Option<String> {
        let active = self.downloading + self.waiting;
        let counted = |count: usize, what: &str| (count > 0).then(|| format!("{count} {what}"));
        let parts: Vec<String> = [
            counted(self.downloading, "downloading"),
            counted(self.waiting, "waiting"),
            // Stopped is Paused wherever the person sees it.
            counted(self.stopped, "paused"),
            self.percent
                .filter(|percent| active > 0 && *percent > 0)
                .map(|percent| format!("{percent}%")),
            counted(self.failed, "failed"),
            counted(self.seeding, "seeding"),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!parts.is_empty()).then(|| parts.join(" · "))
    }
}

/// The site whose check `item` waits for a person to open, if it does.
fn check_site(item: &QueueItem) -> Option<&str> {
    match &item.hold {
        Some(Hold::BrowserCheck { site, .. }) if item.state == QueueState::Waiting => Some(site),
        _ => None,
    }
}

/// What happened to the run, for the notifications.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunEvent {
    /// One of its downloads failed.
    Failed { title: String },
    /// One of its downloads waits for a person to open its site's check (`Hold::BrowserCheck`).
    NeedsCheck { title: String, site: String },
    /// Every one of its downloads has ended: how many finished and how many failed. Cancelled ones aren't counted.
    Ended { finished: usize, failed: usize },
}

/// Which kind of queue notice `notices` emitted, for custom stacking notification tone/grouping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    Failed,
    NeedsCheck,
    Finished { failed: usize },
}

/// A Windows notification's title and text. The UI's texts are in strings.ts; these show outside it, in the same voice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub kind: NoticeKind,
    pub title: String,
    pub body: String,
}

/// The notifications for events that came close together, as Settings → Adding Links asks: one for all the failures
/// among them and one for the downloads waiting for a check (`failures`, both needing the person), then one for a run
/// that ended (`finished`). A run where nothing finished adds nothing to the failures already told.
pub fn notices(events: &[RunEvent], failures: bool, finished: bool) -> Vec<Notice> {
    let mut notices = Vec::new();
    let failed: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            RunEvent::Failed { title } => Some(title.as_str()),
            RunEvent::NeedsCheck { .. } | RunEvent::Ended { .. } => None,
        })
        .collect();
    if failures && !failed.is_empty() {
        notices.push(failure_notice(&failed));
    }
    let checks: Vec<(&str, &str)> = events
        .iter()
        .filter_map(|event| match event {
            RunEvent::NeedsCheck { title, site } => Some((title.as_str(), site.as_str())),
            RunEvent::Failed { .. } | RunEvent::Ended { .. } => None,
        })
        .collect();
    if failures && !checks.is_empty() {
        notices.push(check_notice(&checks));
    }
    for event in events {
        if let RunEvent::Ended {
            finished: done,
            failed,
        } = *event
            && finished
            && !(done == 0 && failures)
        {
            notices.push(ended_notice(done, failed));
        }
    }
    notices
}

/// "Couldn't Download" and the title, or for several, how many and the first titles.
fn failure_notice(titles: &[&str]) -> Notice {
    match titles {
        [title] => Notice {
            kind: NoticeKind::Failed,
            title: "Couldn't Download".to_owned(),
            body: (*title).to_owned(),
        },
        [first, second] => Notice {
            kind: NoticeKind::Failed,
            title: "Couldn't Download 2 Links".to_owned(),
            body: format!("{first} and {second}"),
        },
        [first, second, rest @ ..] => Notice {
            kind: NoticeKind::Failed,
            title: format!("Couldn't Download {} Links", titles.len()),
            body: format!("{first}, {second} and {} more", rest.len()),
        },
        [] => Notice {
            kind: NoticeKind::Failed,
            title: "Couldn't Download".to_owned(),
            body: String::new(),
        },
    }
}

/// "A Download Needs You", with the site and the title, or for several, how many and the first title.
fn check_notice(checks: &[(&str, &str)]) -> Notice {
    match checks {
        [(title, site)] => Notice {
            kind: NoticeKind::NeedsCheck,
            title: "A Download Needs You".to_owned(),
            body: format!(
                "{site} wants to check you're a person before {title}. It waits in Downloads until you open the check."
            ),
        },
        [(first, _), rest @ ..] => Notice {
            kind: NoticeKind::NeedsCheck,
            title: format!("{} Downloads Need You", checks.len()),
            body: format!(
                "{first} and {} more wait in Downloads until you open their checks.",
                rest.len()
            ),
        },
        [] => Notice {
            kind: NoticeKind::NeedsCheck,
            title: "A Download Needs You".to_owned(),
            body: String::new(),
        },
    }
}

/// "All 12 downloads finished", or with failures, "11 of 12 downloads finished · 1 failed".
fn ended_notice(finished: usize, failed: usize) -> Notice {
    let total = finished + failed;
    let body = match (finished, failed) {
        (1, 0) => "Your download finished".to_owned(),
        (_, 0) => format!("All {total} downloads finished"),
        (0, 1) => "Your download failed".to_owned(),
        (0, _) => format!("All {total} downloads failed"),
        _ => format!("{finished} of {total} downloads finished · {failed} failed"),
    };
    Notice {
        kind: NoticeKind::Finished { failed },
        title: "Downloads Finished".to_owned(),
        body,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::downloads::DownloadResult;
    use crate::downloads::tests::item_in;
    use crate::metadata::FileContents;

    fn item(id: i64, state: QueueState) -> QueueItem {
        QueueItem {
            id,
            ..item_in(state)
        }
    }

    fn done(id: i64, size: i64) -> QueueItem {
        QueueItem {
            result: Some(DownloadResult {
                file_path: String::new(),
                file_size: Some(size),
                download_id: id,
            }),
            ..item(id, QueueState::Done)
        }
    }

    fn at(stage: DownloadStage, fraction: f64, total_bytes: Option<u64>) -> DownloadProgress {
        DownloadProgress {
            fraction: Some(fraction),
            total_bytes,
            ..DownloadProgress::at(stage)
        }
    }

    /// A torrent started, in `state`, with `done` of `wanted` bytes.
    fn torrent(id: i64, state: TorrentState, done: u64, wanted: u64) -> Torrent {
        Torrent {
            id,
            info_hash: Some(format!("{id:040x}")),
            v1_hash: None,
            v2_hash: None,
            link: None,
            magnet_link: None,
            name: Some(format!("Torrent {id}")),
            custom_name: None,
            state,
            problem: None,
            reading_since: None,
            video: None,
            destination: None,
            folder: None,
            rule_id: None,
            download_folder: Some(r"D:\Torrents".to_owned()),
            trackers: Vec::new(),
            progress: Some(TorrentProgress {
                id,
                done,
                wanted,
                checked: None,
                download_speed: 0,
                upload_speed: 0,
                wire_download_speed: 0,
                wire_upload_speed: 0,
                peers: 0,
                seeds: 0,
                downloaded: done,
                uploaded: 0,
                seconds_left: None,
                stalled: false,
                seeded_seconds: 0,
                seeding_target: None,
                health: None,
                pieces: None,
            }),
            hold: None,
            added_at: 0,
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
    fn torrents_count_as_downloads_in_the_run() {
        let mut run = QueueRun::default();
        let ready = Torrent {
            download_folder: None,
            progress: None,
            ..torrent(1, TorrentState::Ready, 0, 0)
        };
        run.update_torrents(std::slice::from_ref(&ready));
        assert_eq!(run.summary(), RunSummary::default(), "not started");

        run.update(&[item(5, QueueState::Running)]);
        let mut share = item(6, QueueState::Running);
        share.video.files = Some(FileContents {
            count: 1,
            bytes: 300,
        });
        run.update(&[item(5, QueueState::Done), share.clone()]);
        run.update_torrents(&[
            ready.clone(),
            torrent(2, TorrentState::Downloading, 100, 400),
            torrent(3, TorrentState::Waiting, 0, 300),
        ]);
        let summary = run.summary();
        assert_eq!((summary.downloading, summary.waiting), (2, 1));
        assert_eq!(
            run.summary().tooltip().as_deref(),
            Some("2 downloading · 1 waiting · 31%"),
            "a torrent is a download: (100% + 0% + 25% + 0%) / 4, one size unknown"
        );
        run.progress(6, &at(DownloadStage::Downloading, 0.5, Some(300)));
        run.torrent_progress(&[torrent(2, TorrentState::Downloading, 300, 400)
            .progress
            .unwrap()]);
        assert_eq!(
            run.summary().percent,
            Some(56),
            "(100% + 50% + 75% + 0%) / 4"
        );

        let events = run.update_torrents(&[
            ready.clone(),
            torrent(2, TorrentState::NeedsAttention, 300, 400),
            torrent(3, TorrentState::Finished, 300, 300),
        ]);
        assert_eq!(
            events,
            [RunEvent::Failed {
                title: "Torrent 2".to_owned()
            }]
        );
        assert_eq!(run.summary().failed, 1);
        assert_eq!(
            run.summary().taskbar(),
            TaskbarProgress::Failed(run.summary().percent.unwrap())
        );

        // The queue's last one ends: the run ends with the torrents in it.
        let events = run.update(&[done(6, 300)]);
        assert_eq!(
            events.last(),
            Some(&RunEvent::Ended {
                finished: 3,
                failed: 1
            })
        );
        assert_eq!(run.summary(), RunSummary::default());
    }

    #[test]
    fn a_seed_is_done_in_the_run_and_counted_apart() {
        let mut run = QueueRun::default();
        run.update_torrents(&[torrent(1, TorrentState::Downloading, 100, 400)]);
        // Its files complete, it seeds: done in the run, which ends.
        let events = run.update_torrents(&[torrent(1, TorrentState::Seeding, 400, 400)]);
        assert_eq!(
            events,
            [RunEvent::Ended {
                finished: 1,
                failed: 0
            }]
        );
        let summary = run.summary();
        assert_eq!(summary.seeding, 1);
        assert_eq!(
            summary.taskbar(),
            TaskbarProgress::Hidden,
            "seeding isn't downloading"
        );
        assert_eq!(summary.tooltip().as_deref(), Some("1 seeding"));

        // A seed beside a download: the run is the download's alone.
        run.update_torrents(&[
            torrent(1, TorrentState::Seeding, 400, 400),
            torrent(2, TorrentState::Downloading, 100, 400),
            torrent(3, TorrentState::Seeding, 400, 400),
        ]);
        assert_eq!(
            run.summary().tooltip().as_deref(),
            Some("1 downloading · 25% · 2 seeding")
        );
        assert_eq!(run.summary().taskbar(), TaskbarProgress::Normal(25));
    }

    #[test]
    fn a_run_starts_when_the_queue_gets_busy_and_ends_once_everything_has_ended() {
        let mut run = QueueRun::default();
        run.update(&[item(1, QueueState::Done)]);
        assert_eq!(run.summary(), RunSummary::default(), "nothing started yet");
        assert_eq!(run.summary().taskbar(), TaskbarProgress::Hidden);
        assert_eq!(run.summary().tooltip(), None);

        run.update(&[item(1, QueueState::Done), item(2, QueueState::Stopped)]);
        assert_eq!(
            run.summary(),
            RunSummary {
                stopped: 1,
                ..RunSummary::default()
            },
            "a paused item does not start a run"
        );
        assert_eq!(run.summary().taskbar(), TaskbarProgress::Hidden);
        assert_eq!(run.summary().tooltip().as_deref(), Some("1 paused"));

        run.update(&[
            item(1, QueueState::Done),
            item(2, QueueState::Running),
            item(3, QueueState::Waiting),
        ]);
        let summary = run.summary();
        assert_eq!(
            (summary.downloading, summary.waiting, summary.done),
            (1, 1, 0),
            "an earlier download isn't in it"
        );
        assert_eq!(
            summary.taskbar(),
            TaskbarProgress::Indeterminate,
            "nothing's size is known yet"
        );

        run.update(&[
            item(2, QueueState::Running),
            item(3, QueueState::Running),
            item(4, QueueState::Waiting),
        ]);
        assert_eq!(run.summary().waiting, 1, "one added meanwhile joins");

        run.update(&[done(2, 10), item(3, QueueState::Failed), done(4, 10)]);
        assert_eq!(run.summary(), RunSummary::default(), "it ended");
    }

    #[test]
    fn a_cleared_download_still_counts_and_a_cancelled_one_leaves() {
        let mut run = QueueRun::default();
        run.update(&[
            item(1, QueueState::Running),
            item(2, QueueState::Running),
            item(3, QueueState::Waiting),
        ]);
        run.update(&[
            done(1, 10),
            item(2, QueueState::Running),
            item(3, QueueState::Waiting),
        ]);
        // Clear Finished removes the first; Cancel the third.
        run.update(&[item(2, QueueState::Running)]);
        let summary = run.summary();
        assert_eq!(
            (summary.done, summary.downloading, summary.waiting),
            (1, 1, 0)
        );
        assert_eq!(summary.percent, Some(50));
    }

    #[test]
    fn overall_progress_averages_each_downloads_share_while_a_size_is_unknown() {
        let mut run = QueueRun::default();
        run.update(&[
            item(1, QueueState::Running),
            item(2, QueueState::Running),
            item(3, QueueState::Waiting),
        ]);
        run.progress(1, &at(DownloadStage::Downloading, 0.5, Some(1000)));
        run.progress(2, &at(DownloadStage::Downloading, 0.25, None));
        assert_eq!(run.summary().percent, Some(25), "(50% + 25% + 0%) / 3");
        assert_eq!(run.summary().taskbar(), TaskbarProgress::Normal(25));
    }

    #[test]
    fn overall_progress_goes_by_bytes_when_every_size_is_known() {
        let mut run = QueueRun::default();
        let mut share = item(2, QueueState::Waiting);
        share.video.files = Some(FileContents {
            count: 3,
            bytes: 3000,
        });
        run.update(&[item(1, QueueState::Running), share]);
        run.progress(1, &at(DownloadStage::Downloading, 0.5, Some(1000)));
        assert_eq!(run.summary().percent, Some(12), "500 of 4000 bytes");
    }

    #[test]
    fn a_shared_folder_counts_the_files_picked() {
        let mut run = QueueRun::default();
        let mut share = item(2, QueueState::Waiting);
        share.video.files = Some(FileContents {
            count: 3,
            bytes: 3000,
        });
        share.video.shared_files = [(1000, true), (1000, false), (1000, false)]
            .into_iter()
            .enumerate()
            .map(|(index, (size, picked))| crate::metadata::SharedFile {
                path: format!("Pack/{index}.zip"),
                size,
                picked,
                thumbnail_url: None,
            })
            .collect();
        run.update(&[item(1, QueueState::Running), share]);
        run.progress(1, &at(DownloadStage::Downloading, 0.5, Some(1000)));
        assert_eq!(run.summary().percent, Some(25), "500 of 2000 bytes");
    }

    #[test]
    fn a_videos_audio_comes_after_its_video() {
        let mut run = QueueRun::default();
        run.update(&[item(1, QueueState::Running), item(2, QueueState::Running)]);
        run.progress(1, &at(DownloadStage::DownloadingVideo, 1.0, Some(9000)));
        run.progress(1, &at(DownloadStage::DownloadingAudio, 0.5, Some(1000)));
        run.progress(2, &at(DownloadStage::DownloadingAudio, 0.5, Some(1000)));
        assert_eq!(
            run.summary().percent,
            Some(72),
            "(95% + 50%, audio alone) / 2"
        );
        run.progress(1, &DownloadProgress::at(DownloadStage::Merging));
        assert_eq!(
            run.summary().percent,
            Some(72),
            "merging keeps what it reached"
        );
    }

    #[test]
    fn pausing_everything_hides_the_taskbar_and_failures_turn_it_red() {
        let mut run = QueueRun::default();
        run.update(&[item(1, QueueState::Running), item(2, QueueState::Waiting)]);
        run.progress(1, &at(DownloadStage::Downloading, 0.5, None));
        let events = run.update(&[item(1, QueueState::Stopped), item(2, QueueState::Stopped)]);
        assert!(events.is_empty(), "pausing does not emit RunEvent::Ended");
        assert_eq!(run.summary().percent, None);
        assert_eq!(run.summary().stopped, 2);
        assert_eq!(run.summary().taskbar(), TaskbarProgress::Hidden);
        assert_eq!(run.summary().tooltip().as_deref(), Some("2 paused"));

        let mut resumed_first = item(1, QueueState::Running);
        resumed_first.progress = Some(at(DownloadStage::Downloading, 0.5, None));
        run.update(&[resumed_first, item(2, QueueState::Waiting)]);
        run.update(&[item(1, QueueState::Running), item(2, QueueState::Failed)]);
        assert_eq!(
            run.summary().taskbar(),
            TaskbarProgress::Failed(75),
            "a failed one is over"
        );
        assert_eq!(
            run.summary().tooltip().as_deref(),
            Some("1 downloading · 75% · 1 failed")
        );
    }

    #[test]
    fn paused_downloads_are_excluded_from_active_progress_and_rejoin_when_resumed() {
        let mut run = QueueRun::default();
        let mut first = item(1, QueueState::Running);
        first.video.files = Some(FileContents {
            count: 1,
            bytes: 1000,
        });
        let mut second = item(2, QueueState::Running);
        second.video.files = Some(FileContents {
            count: 1,
            bytes: 3000,
        });
        run.update(&[first.clone(), second.clone()]);
        run.progress(1, &at(DownloadStage::Downloading, 0.5, Some(1000)));
        assert_eq!(run.summary().percent, Some(12), "500 of 4000 bytes");

        let events = run.update(&[first.clone(), item(2, QueueState::Stopped)]);
        assert!(events.is_empty());
        assert_eq!(run.summary().percent, Some(50));
        assert_eq!(run.summary().taskbar(), TaskbarProgress::Normal(50));
        assert_eq!(
            run.summary().tooltip().as_deref(),
            Some("1 downloading · 1 paused · 50%")
        );

        let events = run.update(&[done(1, 1000), item(2, QueueState::Stopped)]);
        assert_eq!(
            events,
            [RunEvent::Ended {
                finished: 1,
                failed: 0
            }]
        );
        assert_eq!(run.summary().percent, None);
        assert_eq!(run.summary().taskbar(), TaskbarProgress::Hidden);
        assert_eq!(run.summary().tooltip().as_deref(), Some("1 paused"));

        let mut resumed = second;
        resumed.progress = Some(at(DownloadStage::Downloading, 0.25, Some(3000)));
        run.update(&[done(1, 1000), resumed]);
        assert_eq!(run.summary().percent, Some(25));
        assert_eq!(run.summary().taskbar(), TaskbarProgress::Normal(25));
        assert_eq!(
            run.summary().tooltip().as_deref(),
            Some("1 downloading · 25%")
        );
    }

    #[test]
    fn paused_torrents_are_excluded_from_active_progress_and_do_not_hold_the_run() {
        let mut run = QueueRun::default();
        let mut download = item(1, QueueState::Running);
        download.video.files = Some(FileContents {
            count: 1,
            bytes: 1000,
        });
        run.update(&[download.clone()]);
        run.progress(1, &at(DownloadStage::Downloading, 0.5, Some(1000)));
        run.update_torrents(&[torrent(10, TorrentState::Downloading, 0, 3000)]);
        assert_eq!(run.summary().percent, Some(12), "500 of 4000 bytes");

        // Pause the torrent: active progress reflects only the queue download.
        let events = run.update_torrents(&[torrent(10, TorrentState::Stopped, 0, 3000)]);
        assert!(events.is_empty());
        assert_eq!(run.summary().percent, Some(50));
        assert_eq!(run.summary().taskbar(), TaskbarProgress::Normal(50));
        assert_eq!(
            run.summary().tooltip().as_deref(),
            Some("1 downloading · 1 paused · 50%")
        );

        // Pause the queue download too: nothing active remains, no Ended event, taskbar hides.
        let events = run.update(&[item(1, QueueState::Stopped)]);
        assert!(events.is_empty());
        assert_eq!(run.summary().percent, None);
        assert_eq!(run.summary().stopped, 2);
        assert_eq!(run.summary().taskbar(), TaskbarProgress::Hidden);
        assert_eq!(run.summary().tooltip().as_deref(), Some("2 paused"));

        // Resume only the torrent while the queue download stays paused.
        run.update_torrents(&[torrent(10, TorrentState::Downloading, 1000, 4000)]);
        assert_eq!(run.summary().taskbar(), TaskbarProgress::Normal(25));
        assert_eq!(
            run.summary().tooltip().as_deref(),
            Some("1 downloading · 1 paused · 25%")
        );

        // Torrent finishes into seeding while the queue download stays paused.
        let events = run.update_torrents(&[torrent(10, TorrentState::Seeding, 4000, 4000)]);
        assert_eq!(
            events,
            [RunEvent::Ended {
                finished: 1,
                failed: 0
            }]
        );
        assert_eq!(run.summary().taskbar(), TaskbarProgress::Hidden);
        assert_eq!(
            run.summary().tooltip().as_deref(),
            Some("1 paused · 1 seeding")
        );

        // Pausing the only active torrent emits no Ended event and hides the taskbar.
        run.update(&[]);
        run.update_torrents(&[torrent(11, TorrentState::Downloading, 500, 1000)]);
        let events = run.update_torrents(&[torrent(11, TorrentState::Stopped, 500, 1000)]);
        assert!(events.is_empty());
        assert_eq!(run.summary().taskbar(), TaskbarProgress::Hidden);
        assert_eq!(run.summary().tooltip().as_deref(), Some("1 paused"));
    }

    fn titled(id: i64, state: QueueState) -> QueueItem {
        let mut item = item(id, state);
        item.video.title = format!("Video {id}");
        item
    }

    fn failed(title: &str) -> RunEvent {
        RunEvent::Failed {
            title: title.to_owned(),
        }
    }

    #[test]
    fn tells_each_failure_once_and_the_end_with_what_finished() {
        let mut run = QueueRun::default();
        let none: Vec<RunEvent> = Vec::new();
        assert_eq!(
            run.update(&[
                titled(1, QueueState::Running),
                titled(2, QueueState::Running),
                titled(3, QueueState::Waiting),
                titled(4, QueueState::Waiting),
            ]),
            none
        );
        let events = run.update(&[
            titled(1, QueueState::Failed),
            titled(2, QueueState::Running),
            titled(3, QueueState::Running),
            titled(4, QueueState::Waiting),
        ]);
        assert_eq!(events, [failed("Video 1")]);
        let events = run.update(&[
            titled(1, QueueState::Failed),
            done(2, 10),
            titled(3, QueueState::Running),
            titled(4, QueueState::Waiting),
        ]);
        assert_eq!(events, none, "a failure is told once");

        // The fourth is cancelled, which isn't a failure, and the third finishes the run.
        let events = run.update(&[titled(1, QueueState::Failed), done(2, 10), done(3, 10)]);
        assert_eq!(
            events,
            [RunEvent::Ended {
                finished: 2,
                failed: 1
            }]
        );
        assert_eq!(
            run.update(&[titled(1, QueueState::Failed), done(2, 10), done(3, 10)]),
            none,
            "it ends once"
        );
    }

    #[test]
    fn a_retried_download_that_fails_again_is_told_again() {
        let mut run = QueueRun::default();
        run.update(&[
            titled(1, QueueState::Running),
            titled(2, QueueState::Running),
        ]);
        assert_eq!(
            run.update(&[
                titled(1, QueueState::Failed),
                titled(2, QueueState::Running)
            ]),
            [failed("Video 1")]
        );
        run.update(&[
            titled(1, QueueState::Waiting),
            titled(2, QueueState::Running),
        ]);
        assert_eq!(
            run.update(&[
                titled(1, QueueState::Failed),
                titled(2, QueueState::Running)
            ]),
            [failed("Video 1")]
        );
    }

    #[test]
    fn failures_that_come_together_are_one_notice() {
        let notice = |title: &str, body: &str| Notice {
            kind: NoticeKind::Failed,
            title: title.to_owned(),
            body: body.to_owned(),
        };
        assert_eq!(
            notices(&[failed("Zoo")], true, true),
            [notice("Couldn't Download", "Zoo")]
        );
        assert_eq!(
            notices(&[failed("Zoo"), failed("Cats")], true, true),
            [notice("Couldn't Download 2 Links", "Zoo and Cats")]
        );
        assert_eq!(
            notices(&[failed("Zoo"), failed("Cats"), failed("Tour")], true, true),
            [notice("Couldn't Download 3 Links", "Zoo, Cats and 1 more")]
        );
        assert_eq!(notices(&[failed("Zoo")], false, true), []);
    }

    #[test]
    fn a_download_waiting_for_a_check_is_told_once_and_doesnt_hold_up_the_run() {
        let mut run = QueueRun::default();
        let held = |id| QueueItem {
            hold: Some(Hold::BrowserCheck {
                site: "MediaFire".to_owned(),
                files: 1,
            }),
            ..titled(id, QueueState::Waiting)
        };
        run.update(&[
            titled(1, QueueState::Running),
            titled(2, QueueState::Running),
        ]);
        let needs_check = RunEvent::NeedsCheck {
            title: "Video 1".to_owned(),
            site: "MediaFire".to_owned(),
        };
        assert_eq!(
            run.update(&[held(1), titled(2, QueueState::Running)]),
            std::slice::from_ref(&needs_check)
        );
        assert_eq!(
            run.update(&[held(1), titled(2, QueueState::Running)]),
            [],
            "told once"
        );
        assert_eq!(
            run.update(&[held(1), done(2, 10)]),
            [RunEvent::Ended {
                finished: 1,
                failed: 0
            }],
            "the run ends without it"
        );
        assert_eq!(
            run.update(&[titled(1, QueueState::Waiting), done(2, 10)]),
            []
        );
        assert_eq!(
            run.summary().waiting,
            1,
            "once past the check, it joins a new run"
        );

        let notice = notices(std::slice::from_ref(&needs_check), true, true);
        assert_eq!(notice[0].title, "A Download Needs You");
        assert_eq!(
            notice[0].body,
            "MediaFire wants to check you're a person before Video 1. It waits in Downloads until you open the check."
        );
        assert_eq!(
            notices(&[needs_check.clone(), needs_check.clone()], true, true)[0].title,
            "2 Downloads Need You"
        );
        assert_eq!(
            notices(&[needs_check], false, true),
            [],
            "told with the failures"
        );
    }

    #[test]
    fn the_end_says_how_many_finished() {
        let ended = |finished, failed| RunEvent::Ended { finished, failed };
        let body = |events: &[RunEvent], failures| {
            notices(events, failures, true)
                .into_iter()
                .map(|notice| notice.body)
                .collect::<Vec<_>>()
        };
        assert_eq!(body(&[ended(12, 0)], true), ["All 12 downloads finished"]);
        assert_eq!(body(&[ended(1, 0)], true), ["Your download finished"]);
        assert_eq!(
            body(&[ended(11, 1)], true),
            ["11 of 12 downloads finished · 1 failed"]
        );
        assert_eq!(
            body(&[failed("Zoo"), ended(0, 1)], true),
            ["Zoo"],
            "nothing finished: the failure says it all"
        );
        assert_eq!(
            body(&[ended(0, 3)], false),
            ["All 3 downloads failed"],
            "unless failures aren't told"
        );
        assert_eq!(notices(&[ended(12, 0)], true, false), []);
        assert_eq!(
            notices(&[failed("Zoo"), ended(1, 1)], true, true)
                .iter()
                .map(|notice| notice.title.as_str())
                .collect::<Vec<_>>(),
            ["Couldn't Download", "Downloads Finished"],
            "the failure first"
        );
    }

    #[test]
    fn the_tooltip_leaves_out_what_is_zero() {
        let summary = RunSummary {
            downloading: 3,
            failed: 1,
            percent: Some(45),
            ..RunSummary::default()
        };
        assert_eq!(
            summary.tooltip().as_deref(),
            Some("3 downloading · 45% · 1 failed")
        );
        let starting = RunSummary {
            waiting: 2,
            percent: Some(0),
            ..RunSummary::default()
        };
        assert_eq!(starting.tooltip().as_deref(), Some("2 waiting"));
        let paused_only = RunSummary {
            stopped: 2,
            percent: Some(50),
            ..RunSummary::default()
        };
        assert_eq!(paused_only.tooltip().as_deref(), Some("2 paused"));
    }
}
