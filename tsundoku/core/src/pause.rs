//! Pause Everything (the title bar's Pause button, its right-click menu and the tray's Pause Everything): what Tsundoku
//! does by itself, paused at once, or each part of it apart from the others: the downloads, the torrents downloading,
//! the torrents seeding and the clipboard watcher. What's paused is kept in settings.json (`Settings::paused`), so it
//! stays paused across a restart until it's resumed.
//!
//! A part paused holds back what it would start rather than pausing each of its items as their own Pause does, so
//! resuming it picks up exactly what was going, while an item paused by hand stays paused:
//! - **Downloads** (`DownloadQueue::set_paused`): none starts, those running go back in line keeping their partial
//!   files, and each waiting one says so (`Hold::Paused`). Those that were running start first once resumed.
//! - **Torrents** (`Torrents::set_paused`): none starts downloading and no magnet link's file list starts being read;
//!   those downloading go back in line, first, keeping what they downloaded, as Stop keeps it.
//! - **Seeding** (`Torrents::set_seeding_paused`): the seeds stop sharing, still Seeding, their time seeding not
//!   counted meanwhile; a torrent completed meanwhile, or seeding again by Resume Seeding, waits with them.
//! - **Watch Clipboard** (`PendingLinks::set_clipboard_paused`): copies are left alone, and what was copied meanwhile is
//!   never caught; Settings' Watch Clipboard stays as it was. Turning that switch on or off ends its pause.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::downloads::{DownloadError, DownloadQueue};
use crate::pending::PendingLinks;
use crate::torrents::Torrents;
use crate::watched::WatchedSources;

/// What's paused now. Saved in settings.json; a part missing from it (settings from before 0.2.91, or `watched` from
/// before 0.2.130) runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct Paused {
    pub downloads: bool,
    /// The torrents downloading, and the magnet links whose file lists are to be read.
    pub torrents: bool,
    pub seeding: bool,
    /// The clipboard watcher, while Watch Clipboard is on.
    pub clipboard: bool,
    /// Scheduled Watched checks, while a schedule is enabled.
    pub watched: bool,
}

impl Paused {
    /// Whether anything is paused (transfers or automation monitors).
    pub fn any(self) -> bool {
        self.any_transfers() || self.clipboard || self.watched
    }

    /// Whether any transfer part (downloads, torrent downloads, or seeding) is paused.
    pub fn any_transfers(self) -> bool {
        self.downloads || self.torrents || self.seeding
    }

    /// Everything paused: the clipboard watcher only while it's on (`watching`), and scheduled Watched checks only
    /// while a schedule is enabled (`scheduled_watched`).
    pub fn everything(watching: bool, scheduled_watched: bool) -> Self {
        Self {
            downloads: true,
            torrents: true,
            seeding: true,
            clipboard: watching,
            watched: scheduled_watched,
        }
    }

    /// The tray's Pause Everything: everything resumed when anything is paused, else everything paused.
    pub fn toggled(self, watching: bool, scheduled_watched: bool) -> Self {
        if self.any() {
            Self::default()
        } else {
            Self::everything(watching, scheduled_watched)
        }
    }

    /// The title bar Pause button's click and the tray's Pause Transfers: resumes downloads, torrent downloads, and
    /// seeding when any transfer is paused, else pauses all three, leaving automation monitors untouched.
    pub fn toggled_transfers(self) -> Self {
        let pause = !self.any_transfers();
        Self {
            downloads: pause,
            torrents: pause,
            seeding: pause,
            ..self
        }
    }
}

/// Pauses or resumes each part as `wanted` says, leaving alone those already so, and answers what's paused now: the
/// clipboard watcher is paused only while Watch Clipboard is on, and scheduled Watched checks only while a schedule is
/// enabled. A part that couldn't save its choice stops there, with the error, those before it changed.
pub fn apply(
    wanted: Paused,
    queue: &DownloadQueue,
    torrents: &Torrents,
    pending: &PendingLinks,
    watched: &WatchedSources,
) -> Result<Paused, DownloadError> {
    let wanted = Paused {
        clipboard: wanted.clipboard && pending.options().watch_clipboard,
        watched: wanted.watched && watched.schedule_enabled(),
        ..wanted
    };
    queue.set_paused(wanted.downloads)?;
    pending.wake_reader();
    if let Some(previews) = crate::preview_thumbnails::previews() {
        previews.wake();
    }
    torrents.set_paused(wanted.torrents)?;
    torrents.set_seeding_paused(wanted.seeding)?;
    pending.set_clipboard_paused(wanted.clipboard)?;
    watched.set_schedule_paused(wanted.watched)?;
    Ok(wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_click_pauses_everything_or_resumes_everything() {
        let nothing = Paused::default();
        assert!(!nothing.any());
        assert_eq!(
            nothing.toggled(true, true),
            Paused {
                downloads: true,
                torrents: true,
                seeding: true,
                clipboard: true,
                watched: true,
            }
        );
        assert_eq!(
            nothing.toggled(false, false),
            Paused {
                clipboard: false,
                watched: false,
                ..Paused::everything(true, true)
            },
            "the watcher and scheduled checks aren't paused while off"
        );
        let seeding_only = Paused {
            seeding: true,
            ..Paused::default()
        };
        assert!(seeding_only.any());
        assert_eq!(
            seeding_only.toggled(true, true),
            nothing,
            "anything paused: everything resumes"
        );
    }

    #[test]
    fn settings_from_before_pause_run_and_a_part_missing_runs() {
        let read: Paused = serde_json::from_str(r#"{"seeding":true}"#).unwrap();
        assert_eq!(
            read,
            Paused {
                seeding: true,
                ..Paused::default()
            }
        );
    }

    #[test]
    fn toggled_transfers_pauses_and_resumes_only_transfers_leaving_monitors_untouched() {
        let nothing = Paused::default();
        assert!(!nothing.any_transfers());
        assert_eq!(
            nothing.toggled_transfers(),
            Paused {
                downloads: true,
                torrents: true,
                seeding: true,
                clipboard: false,
                watched: false,
            }
        );

        let mixed = Paused {
            downloads: false,
            torrents: false,
            seeding: true,
            clipboard: true,
            watched: true,
        };
        assert!(mixed.any_transfers());
        assert_eq!(
            mixed.toggled_transfers(),
            Paused {
                downloads: false,
                torrents: false,
                seeding: false,
                clipboard: true,
                watched: true,
            }
        );

        let clipboard_only = Paused {
            clipboard: true,
            ..Paused::default()
        };
        assert!(!clipboard_only.any_transfers());
        assert!(clipboard_only.any());
        let with_transfers_paused = clipboard_only.toggled_transfers();
        assert_eq!(
            with_transfers_paused,
            Paused {
                downloads: true,
                torrents: true,
                seeding: true,
                clipboard: true,
                watched: false,
            }
        );
        assert_eq!(with_transfers_paused.toggled_transfers(), clipboard_only);
    }
}
