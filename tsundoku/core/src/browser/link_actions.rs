//! What the menu of a badge on a page can do with the work behind it, found by the link's address alone.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::url_status::{Candidate, LinkState, Queued, resolve_url_statuses_with_snapshots};
use crate::downloads::{QueueItem, QueueState};
use crate::history::{History, PastDownload};
use crate::pending::PendingLink;
use crate::torrents::{Torrent, TorrentState};

/// One entry of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LinkAction {
    ShowInFolder,
    OpenInApp,
    Pause,
    Resume,
    Retry,
    DownloadAgain,
}

/// The view a work is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum LinkView {
    Pending,
    Queue,
    Torrents,
    History,
}

/// What the main window shows when the menu asks for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LinkToShow {
    pub view: LinkView,
    /// What the history is searched for.
    pub search: Option<String>,
    /// The link to fetch as if it had been pasted, for Download Again, instead of opening a view.
    pub link: Option<String>,
}

/// A download or a torrent the menu can pause, resume or retry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Controlled {
    pub is_torrent: bool,
    pub id: i64,
    pub action: LinkAction,
}

/// What's behind a link on a page.
#[derive(Debug, Clone, PartialEq)]
pub struct FoundLink {
    pub view: LinkView,
    pub controlled: Option<Controlled>,
    /// Its last download, with its title, and the address to download it again from.
    pub downloaded: Option<(PastDownload, String, String)>,
}

impl FoundLink {
    /// What can be done with it now, in the menu's order.
    pub fn actions(&self) -> Vec<LinkAction> {
        let downloaded = self.downloaded.as_ref().map(|(download, ..)| download);
        let file_is_there = downloaded.is_some_and(|download| download.file_exists);
        [
            file_is_there.then_some(LinkAction::ShowInFolder),
            Some(LinkAction::OpenInApp),
            self.controlled.map(|controlled| controlled.action),
            downloaded.map(|_| LinkAction::DownloadAgain),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Where Open in Tsundoku goes: the view it's in, the history searched for its title.
    pub fn shown(&self) -> LinkToShow {
        let title = self
            .downloaded
            .as_ref()
            .filter(|_| self.view == LinkView::History)
            .map(|(_, title, link)| if title.trim().is_empty() { link } else { title });
        LinkToShow {
            view: self.view,
            search: title.cloned(),
            link: None,
        }
    }

    /// What Download Again fetches, as the history's own does.
    pub fn again(&self) -> Option<LinkToShow> {
        let (_, _, link) = self.downloaded.as_ref()?;
        Some(LinkToShow {
            view: LinkView::Pending,
            search: None,
            link: Some(link.clone()),
        })
    }
}

/// What `url` leads to in Tsundoku, or `None` when it isn't there (any more).
pub fn find_link(
    url: &str,
    history: &History,
    pending: &[PendingLink],
    queue: &[QueueItem],
    torrents: &[Torrent],
) -> Option<FoundLink> {
    let check =
        resolve_url_statuses_with_snapshots(&[url.to_owned()], history, pending, queue, torrents);
    let state = check.marks.get(url)?.state;
    let candidate = Candidate::of(url)?;
    // The mark says what is happening to it: of several items for one work, the one that has this state.
    let has_state = |add: &dyn Fn(&mut Queued)| {
        let mut only = Queued::default();
        add(&mut only);
        only.mark_of(&candidate)
            .is_some_and(|mark| mark.state == state)
    };
    let downloaded = check.known_by.get(url).and_then(|(site, id)| {
        let download = history.last_download(site, id).ok()??;
        let (title, link) = history.title_and_link(site, id).ok()??;
        // The history has the page a browser file came from: the file's own link is the one on the page.
        let link = if check.to_files.contains(url) {
            url.to_owned()
        } else {
            link
        };
        Some((download, title, link))
    });

    let is_downloaded = matches!(state, LinkState::Downloaded | LinkState::Partly);
    let torrent = torrents
        .iter()
        .find(|torrent| !is_downloaded && has_state(&|only| only.add_torrent(torrent)));
    let item = queue
        .iter()
        .find(|item| !is_downloaded && has_state(&|only| only.add_download(item)));
    let (view, controlled) = if is_downloaded {
        (LinkView::History, None)
    } else if let Some(item) = item {
        let action = match item.state {
            QueueState::Running | QueueState::Waiting => Some(LinkAction::Pause),
            QueueState::Stopped => Some(LinkAction::Resume),
            QueueState::Failed => Some(LinkAction::Retry),
            QueueState::Done => None,
        };
        let controlled = action.map(|action| Controlled {
            is_torrent: false,
            id: item.id,
            action,
        });
        (LinkView::Queue, controlled)
    } else if let Some(torrent) = torrent {
        let action = match torrent.state {
            TorrentState::Checking | TorrentState::Downloading | TorrentState::Waiting => {
                Some(LinkAction::Pause)
            }
            TorrentState::Stopped => Some(LinkAction::Resume),
            TorrentState::NeedsAttention => Some(LinkAction::Retry),
            _ => None,
        };
        let controlled = action.map(|action| Controlled {
            is_torrent: true,
            id: torrent.id,
            action,
        });
        (LinkView::Torrents, controlled)
    } else {
        (LinkView::Pending, None)
    };
    Some(FoundLink {
        view,
        controlled,
        downloaded,
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::super::url_status::tests::{
        sample_pending, sample_queue_item, sample_torrent, sample_video,
    };
    use super::*;
    use crate::database::Database;
    use crate::history::NewDownload;
    use crate::rules::DownloadKind;

    fn link(id: u32) -> String {
        format!("https://www.pixiv.net/en/artworks/{id}")
    }

    fn work(id: u32) -> crate::metadata::VideoInfo {
        sample_video(
            "pixiv",
            &id.to_string(),
            &format!("https://www.pixiv.net/artworks/{id}"),
        )
    }

    fn record(history: &History, id: u32, file: &Path) {
        record_video(history, &work(id), file);
    }

    fn record_video(history: &History, video: &crate::metadata::VideoInfo, file: &Path) -> i64 {
        history
            .record(
                video,
                &NewDownload {
                    preset: String::new(),
                    file_path: file.display().to_string(),
                    files: Vec::new(),
                    file_size: None,
                    format: None,
                    downloaded_at: 1,
                    origin: Default::default(),
                    kind: DownloadKind::Post,
                    share_paths: Vec::new(),
                    rule_details: Default::default(),
                },
            )
            .unwrap()
    }

    #[test]
    fn offers_only_what_can_be_done_with_a_work() {
        let folder = tempfile::tempdir().unwrap();
        let database = Arc::new(Database::open_in_memory().unwrap());
        let history =
            History::new(Arc::clone(&database), folder.path().join("archive.txt")).unwrap();
        let kept = folder.path().join("1.jpg");
        std::fs::write(&kept, "image").unwrap();
        record(&history, 1, &kept);
        record(&history, 2, &folder.path().join("deleted.jpg"));
        // Downloaded before, and again now.
        record(&history, 3, &kept);

        let queue = [
            (3, QueueState::Running),
            (4, QueueState::Waiting),
            (5, QueueState::Stopped),
            (6, QueueState::Failed),
            // Done: the history has it, or nothing does.
            (7, QueueState::Done),
        ]
        .map(|(id, state)| QueueItem {
            state,
            ..sample_queue_item(i64::from(id), work(id))
        });
        let pending = [
            sample_pending(1, &link(8)),
            // Pending as well as paused: the download is what needs the person.
            sample_pending(2, &link(5)),
        ];
        let hash = "a".repeat(40);
        let magnet = format!("magnet:?xt=urn:btih:{hash}");
        let torrents = [Torrent {
            v1_hash: Some(hash),
            ..sample_torrent(9, TorrentState::Stopped)
        }];
        let find = |url: &str| find_link(url, &history, &pending, &queue, &torrents);

        use LinkAction::*;
        let found = find(&link(1)).unwrap();
        assert_eq!(found.actions(), [ShowInFolder, OpenInApp, DownloadAgain]);
        assert_eq!(
            found.shown(),
            LinkToShow {
                view: LinkView::History,
                search: Some("Sample".to_owned()),
                link: None
            }
        );
        assert_eq!(
            found.again().unwrap().link.as_deref(),
            Some("https://www.pixiv.net/artworks/1")
        );
        assert_eq!(
            find(&link(2)).unwrap().actions(),
            [OpenInApp, DownloadAgain],
            "its file is gone"
        );

        let state = |url: &str| {
            let found = find(url).unwrap();
            let controlled = found.controlled.map(|it| (it.is_torrent, it.id));
            (found.view, controlled, found.actions())
        };
        let queued = |id: i64| Some((false, id));
        assert_eq!(
            state(&link(3)),
            (
                LinkView::History,
                None,
                vec![ShowInFolder, OpenInApp, DownloadAgain]
            ),
            "downloaded wins, as on its badge"
        );
        assert_eq!(
            state(&link(4)),
            (LinkView::Queue, queued(4), vec![OpenInApp, Pause])
        );
        assert_eq!(
            state(&link(5)),
            (LinkView::Queue, queued(5), vec![OpenInApp, Resume])
        );
        assert_eq!(
            state(&link(6)),
            (LinkView::Queue, queued(6), vec![OpenInApp, Retry])
        );
        assert_eq!(state(&link(8)), (LinkView::Pending, None, vec![OpenInApp]));
        assert_eq!(
            state(&magnet),
            (LinkView::Torrents, Some((true, 9)), vec![OpenInApp, Resume])
        );

        // A browser file, known in the history by its page: downloaded again from the link on that page.
        let page = "https://example.com/files";
        let file = "https://example.com/attachment?id=5";
        let recorded = record_video(&history, &sample_video("example.com", "b", page), &kept);
        history.keep_file_link(recorded, file).unwrap();
        for address in [page, file] {
            let again = find(address).unwrap().again().unwrap();
            assert_eq!(again.link.as_deref(), Some(address));
        }
        assert_eq!(find(&link(7)), None);
        assert_eq!(find(&link(99)), None);
        assert_eq!(find("not a link"), None);
    }
}
