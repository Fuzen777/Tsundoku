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

/// What's paused now. Saved in settings.json; a part missing from it (settings from before 0.2.91) runs.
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
}

impl Paused {
    /// Whether anything is paused: the button's click then resumes everything.
    pub fn any(self) -> bool {
        self.downloads || self.torrents || self.seeding || self.clipboard
    }

    /// Everything paused: the clipboard watcher only while it's on (`watching`), as there's nothing else to pause.
    pub fn everything(watching: bool) -> Self {
        Self {
            downloads: true,
            torrents: true,
            seeding: true,
            clipboard: watching,
        }
    }

    /// The button's click, and the tray's Pause Everything: everything resumed when anything is paused, else everything
    /// paused.
    pub fn toggled(self, watching: bool) -> Self {
        if self.any() {
            Self::default()
        } else {
            Self::everything(watching)
        }
    }
}

/// Pauses or resumes each part as `wanted` says, leaving alone those already so, and answers what's paused now: the
/// clipboard watcher is paused only while Watch Clipboard is on. A part that couldn't save its choice stops there, with
/// the error, those before it changed.
pub fn apply(
    wanted: Paused,
    queue: &DownloadQueue,
    torrents: &Torrents,
    pending: &PendingLinks,
) -> Result<Paused, DownloadError> {
    let wanted = Paused {
        clipboard: wanted.clipboard && pending.options().watch_clipboard,
        ..wanted
    };
    queue.set_paused(wanted.downloads)?;
    torrents.set_paused(wanted.torrents)?;
    torrents.set_seeding_paused(wanted.seeding)?;
    pending.set_clipboard_paused(wanted.clipboard)?;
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
            nothing.toggled(true),
            Paused {
                downloads: true,
                torrents: true,
                seeding: true,
                clipboard: true,
            }
        );
        assert_eq!(
            nothing.toggled(false),
            Paused {
                clipboard: false,
                ..Paused::everything(true)
            },
            "the watcher isn't paused while it's off"
        );
        let seeding_only = Paused {
            seeding: true,
            ..Paused::default()
        };
        assert!(seeding_only.any());
        assert_eq!(
            seeding_only.toggled(true),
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
}
