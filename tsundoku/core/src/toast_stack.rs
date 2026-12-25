//! Shared notification wire types (used by the browser extension bridge `TSUN-145`) and burst-coalescing mapping
//! helpers for `tauri-plugin-fuzen-notifications`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Which view clicking a toast opens in Tsundoku's main window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum NotificationTarget {
    Pending,
    Queue,
    Torrents,
    Watched,
}

impl NotificationTarget {
    pub fn id(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Queue => "queue",
            Self::Torrents => "torrents",
            Self::Watched => "watched",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "Pending",
            Self::Queue => "Downloads",
            Self::Torrents => "Torrents",
            Self::Watched => "Feeds",
        }
    }
}

/// Visual tone of a toast card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum NotificationTone {
    Info,
    Success,
    Warning,
    Error,
}

/// Logical category of a notification, used for burst coalescing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum NotificationKind {
    AddedToPending,
    Downloading,
    AddedToTorrents,
    NothingToAdd,
    StartedPending,
    AlreadyDownloaded,
    DownloadFailed,
    DownloadCheck,
    RunFinished,
    PixivWarning,
    WatchedFound,
    BrowserTaken,
    BrowserAdopted,
    ExtensionNotice,
}

/// Returns the burst-coalescing key for `kind`.
pub fn coalesce_key(kind: NotificationKind) -> &'static str {
    match kind {
        NotificationKind::AddedToPending => "addedToPending",
        NotificationKind::Downloading => "downloading",
        NotificationKind::AddedToTorrents => "addedToTorrents",
        NotificationKind::NothingToAdd => "nothingToAdd",
        NotificationKind::StartedPending => "startedPending",
        NotificationKind::AlreadyDownloaded => "alreadyDownloaded",
        NotificationKind::DownloadFailed => "downloadFailed",
        NotificationKind::DownloadCheck => "downloadCheck",
        NotificationKind::RunFinished => "runFinished",
        NotificationKind::PixivWarning => "pixivWarning",
        NotificationKind::WatchedFound => "watchedFound",
        NotificationKind::BrowserTaken => "browserTaken",
        NotificationKind::BrowserAdopted => "browserAdopted",
        NotificationKind::ExtensionNotice => "extensionNotice",
    }
}

/// Whether `kind` coalesces only when titles match (`ExtensionNotice`) rather than across all cards of its kind.
pub fn uses_title_scope(kind: NotificationKind) -> bool {
    kind == NotificationKind::ExtensionNotice
}

/// Returns optional `(title, message)` `{count}` templates used when burst events coalesce in-place.
pub fn coalesced_copy_template(
    kind: NotificationKind,
) -> (Option<&'static str>, Option<&'static str>) {
    match kind {
        NotificationKind::AddedToPending => (
            Some("Added to Pending"),
            Some("{count} links added to Pending."),
        ),
        NotificationKind::Downloading => (
            Some("Downloading"),
            Some("{count} links started downloading."),
        ),
        NotificationKind::AddedToTorrents => (
            Some("Added to Torrents"),
            Some("{count} torrents added to Torrents."),
        ),
        NotificationKind::StartedPending => (
            Some("Started"),
            Some("{count} pending links were added to Downloads."),
        ),
        NotificationKind::AlreadyDownloaded => (
            Some("Already Downloaded"),
            Some("{count} downloads were downloaded before — sent to Pending."),
        ),
        NotificationKind::WatchedFound => (
            Some("Feeds"),
            Some("{count} new items found across watched checks."),
        ),
        NotificationKind::BrowserTaken => (
            Some("Taken by Tsundoku"),
            Some("{count} downloads taken from your browser."),
        ),
        NotificationKind::BrowserAdopted => (
            Some("Adopted by Tsundoku"),
            Some("{count} downloads adopted from your browser."),
        ),
        _ => (None, None),
    }
}

/// Input submitted when an app notification fires.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationInput {
    pub kind: NotificationKind,
    pub tone: NotificationTone,
    pub target: NotificationTarget,
    pub title: String,
    pub body: String,
    pub count: u32,
}

impl NotificationInput {
    /// Creates an informational notification (`count = 1`).
    pub fn info(
        kind: NotificationKind,
        target: NotificationTarget,
        title: impl Into<String>,
        body: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            tone: NotificationTone::Info,
            target,
            title: title.into(),
            body: body.into(),
            count: 1,
        }
    }

    /// Sets the item count carried by this notification (clamped to at least 1).
    pub fn with_count(mut self, count: u32) -> Self {
        self.count = count.max(1);
        self
    }

    /// Overrides the tone of this notification.
    pub fn with_tone(mut self, tone: NotificationTone) -> Self {
        self.tone = tone;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_kinds_to_coalesce_keys_and_templates() {
        assert_eq!(
            coalesce_key(NotificationKind::AddedToPending),
            "addedToPending"
        );
        assert!(uses_title_scope(NotificationKind::ExtensionNotice));
        assert!(!uses_title_scope(NotificationKind::BrowserTaken));
        assert_eq!(
            coalesced_copy_template(NotificationKind::AlreadyDownloaded),
            (
                Some("Already Downloaded"),
                Some("{count} downloads were downloaded before — sent to Pending."),
            )
        );
        assert_eq!(
            coalesced_copy_template(NotificationKind::ExtensionNotice),
            (None, None)
        );
    }
}
