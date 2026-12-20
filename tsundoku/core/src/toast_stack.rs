//! Custom stacking toast state: maintains up to `MAX_VISIBLE` active notifications and coalesces rapid bursts of
//! identical `NotificationKind` events within `COALESCE_WINDOW` in-place so the overlay updates an existing card rather
//! than flooding the screen.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Maximum number of stacked toast cards visible at once.
pub const MAX_VISIBLE: usize = 5;

/// Rapid identical-kind events arriving within this window coalesce in-place onto the matching active toast.
pub const COALESCE_WINDOW: Duration = Duration::from_secs(1);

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

/// A single toast card rendered by the custom overlay window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NotificationToast {
    #[ts(type = "number")]
    pub id: u64,
    pub kind: NotificationKind,
    pub tone: NotificationTone,
    pub target: NotificationTarget,
    pub title: String,
    pub body: String,
    pub count: u32,
    pub revision: u32,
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

struct ActiveToast {
    toast: NotificationToast,
    updated_at: Instant,
}

/// Pure-Rust bounded, burst-coalescing stack of active custom toast notifications.
#[derive(Default)]
pub struct ToastStack {
    next_id: u64,
    items: Vec<ActiveToast>,
}

impl ToastStack {
    /// Pushes `input` at `now`, coalescing into an existing matching-kind toast within `COALESCE_WINDOW` or appending
    /// a new card (evicting the oldest card if the stack exceeds `MAX_VISIBLE`). Returns the updated snapshot.
    pub fn push(&mut self, now: Instant, input: NotificationInput) -> Vec<NotificationToast> {
        let added = input.count.max(1);
        if let Some(existing) = self.items.iter_mut().rev().find(|item| {
            item.toast.kind == input.kind
                && (input.kind != NotificationKind::ExtensionNotice
                    || item.toast.title == input.title)
                && now.saturating_duration_since(item.updated_at) <= COALESCE_WINDOW
        }) {
            existing.toast.count = existing.toast.count.saturating_add(added);
            existing.toast.revision = existing.toast.revision.saturating_add(1);
            existing.toast.tone = input.tone;
            existing.toast.target = input.target;
            let (title, body) =
                coalesced_copy(input.kind, existing.toast.count, &input.title, &input.body);
            existing.toast.title = title;
            existing.toast.body = body;
            existing.updated_at = now;
            return self.snapshot();
        }

        self.next_id += 1;
        let id = self.next_id;
        self.items.push(ActiveToast {
            toast: NotificationToast {
                id,
                kind: input.kind,
                tone: input.tone,
                target: input.target,
                title: input.title,
                body: input.body,
                count: added,
                revision: 0,
            },
            updated_at: now,
        });
        while self.items.len() > MAX_VISIBLE {
            self.items.remove(0);
        }
        self.snapshot()
    }

    /// Dismisses a single toast by `id`, returning the remaining snapshot.
    pub fn dismiss(&mut self, id: u64) -> Vec<NotificationToast> {
        self.items.retain(|item| item.toast.id != id);
        self.snapshot()
    }

    /// Clears all active toasts.
    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Returns true when no active toast remains.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Returns the ordered list of active toasts (oldest first, newest last).
    pub fn snapshot(&self) -> Vec<NotificationToast> {
        self.items.iter().map(|item| item.toast.clone()).collect()
    }
}

fn coalesced_copy(
    kind: NotificationKind,
    count: u32,
    latest_title: &str,
    latest_body: &str,
) -> (String, String) {
    match kind {
        NotificationKind::AddedToPending => (
            "Added to Pending".to_owned(),
            format!("{count} links added to Pending."),
        ),
        NotificationKind::Downloading => (
            "Downloading".to_owned(),
            format!("{count} links started downloading."),
        ),
        NotificationKind::AddedToTorrents => (
            "Added to Torrents".to_owned(),
            format!("{count} torrents added to Torrents."),
        ),
        NotificationKind::StartedPending => (
            "Started".to_owned(),
            format!("{count} pending links were added to Downloads."),
        ),
        NotificationKind::AlreadyDownloaded => (
            "Already Downloaded".to_owned(),
            format!("{count} downloads were downloaded before — sent to Pending."),
        ),
        NotificationKind::WatchedFound => (
            "Watched".to_owned(),
            format!("{count} new items found across watched checks."),
        ),
        NotificationKind::BrowserTaken => (
            "Taken by Tsundoku".to_owned(),
            format!("{count} downloads taken from your browser."),
        ),
        NotificationKind::BrowserAdopted => (
            "Adopted by Tsundoku".to_owned(),
            format!("{count} downloads adopted from your browser."),
        ),
        _ => (latest_title.to_owned(), latest_body.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_identical_kinds_within_window_in_place() {
        let mut stack = ToastStack::default();
        let t0 = Instant::now();

        let first = stack.push(
            t0,
            NotificationInput::info(
                NotificationKind::AddedToPending,
                NotificationTarget::Pending,
                "Added to Pending",
                "Clip one",
            ),
        );
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].count, 1);
        assert_eq!(first[0].revision, 0);

        let second = stack.push(
            t0 + Duration::from_millis(400),
            NotificationInput::info(
                NotificationKind::AddedToPending,
                NotificationTarget::Pending,
                "Added to Pending",
                "Clip two",
            ),
        );
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].id, first[0].id);
        assert_eq!(second[0].count, 2);
        assert_eq!(second[0].revision, 1);
        assert_eq!(second[0].body, "2 links added to Pending.");

        let third = stack.push(
            t0 + Duration::from_millis(800),
            NotificationInput::info(
                NotificationKind::AddedToPending,
                NotificationTarget::Pending,
                "Added to Pending",
                "More clips",
            )
            .with_count(3),
        );
        assert_eq!(third.len(), 1);
        assert_eq!(third[0].count, 5);
        assert_eq!(third[0].revision, 2);
        assert_eq!(third[0].body, "5 links added to Pending.");
    }

    #[test]
    fn stacks_distinct_kinds_and_separates_expired_windows() {
        let mut stack = ToastStack::default();
        let t0 = Instant::now();

        stack.push(
            t0,
            NotificationInput::info(
                NotificationKind::AddedToPending,
                NotificationTarget::Pending,
                "Added to Pending",
                "First link",
            ),
        );
        let two = stack.push(
            t0 + Duration::from_millis(200),
            NotificationInput::info(
                NotificationKind::AddedToTorrents,
                NotificationTarget::Torrents,
                "Added to Torrents",
                "Torrent 1",
            ),
        );
        assert_eq!(two.len(), 2, "distinct kinds never merge");

        let three = stack.push(
            t0 + Duration::from_millis(1200),
            NotificationInput::info(
                NotificationKind::AddedToPending,
                NotificationTarget::Pending,
                "Added to Pending",
                "Later link",
            ),
        );
        assert_eq!(three.len(), 3, "past 1s window opens a fresh card");
    }

    #[test]
    fn caps_visible_toasts_at_five_and_dismisses_cleanly() {
        let mut stack = ToastStack::default();
        let mut t = Instant::now();
        for index in 1..=7_u32 {
            t += Duration::from_millis(1200);
            stack.push(
                t,
                NotificationInput::info(
                    NotificationKind::Downloading,
                    NotificationTarget::Queue,
                    "Downloading",
                    format!("Item {index}"),
                ),
            );
        }
        let visible = stack.snapshot();
        assert_eq!(visible.len(), MAX_VISIBLE);
        assert_eq!(visible[0].body, "Item 3");
        assert_eq!(visible[4].body, "Item 7");

        let remaining = stack.dismiss(visible[0].id);
        assert_eq!(remaining.len(), 4);
        assert!(!stack.is_empty());

        stack.clear();
        assert!(stack.is_empty());
    }

    #[test]
    fn coalesces_already_downloaded_notifications_targeting_pending() {
        let mut stack = ToastStack::default();
        let t0 = Instant::now();
        stack.push(
            t0,
            NotificationInput::info(
                NotificationKind::AlreadyDownloaded,
                NotificationTarget::Pending,
                "Already Downloaded",
                "first.zip was downloaded before — sent to Pending.",
            )
            .with_tone(NotificationTone::Warning),
        );
        let coalesced = stack.push(
            t0 + Duration::from_millis(300),
            NotificationInput::info(
                NotificationKind::AlreadyDownloaded,
                NotificationTarget::Pending,
                "Already Downloaded",
                "second.zip was downloaded before — sent to Pending.",
            )
            .with_tone(NotificationTone::Warning),
        );
        assert_eq!(coalesced.len(), 1);
        assert_eq!(coalesced[0].target, NotificationTarget::Pending);
        assert_eq!(coalesced[0].count, 2);
        assert_eq!(
            coalesced[0].body,
            "2 downloads were downloaded before — sent to Pending."
        );
    }

    #[test]
    fn coalesces_browser_taken_and_adopted_and_separates_distinct_extension_notices() {
        let mut stack = ToastStack::default();
        let t0 = Instant::now();

        stack.push(
            t0,
            NotificationInput::info(
                NotificationKind::BrowserTaken,
                NotificationTarget::Queue,
                "Taken by Tsundoku",
                "first.zip",
            )
            .with_tone(NotificationTone::Success),
        );
        let taken = stack.push(
            t0 + Duration::from_millis(200),
            NotificationInput::info(
                NotificationKind::BrowserTaken,
                NotificationTarget::Queue,
                "Taken by Tsundoku",
                "second.zip",
            )
            .with_tone(NotificationTone::Success),
        );
        assert_eq!(taken.len(), 1);
        assert_eq!(taken[0].count, 2);
        assert_eq!(taken[0].title, "Taken by Tsundoku");
        assert_eq!(taken[0].body, "2 downloads taken from your browser.");

        // Distinct kinds (e.g. AddedToTorrents alongside BrowserTaken) stack separately.
        let stacked = stack.push(
            t0 + Duration::from_millis(300),
            NotificationInput::info(
                NotificationKind::AddedToTorrents,
                NotificationTarget::Torrents,
                "Added to Torrents",
                "Release Pack",
            ),
        );
        assert_eq!(stacked.len(), 2);

        // BrowserAdopted coalesces independently from BrowserTaken.
        stack.push(
            t0 + Duration::from_millis(350),
            NotificationInput::info(
                NotificationKind::BrowserAdopted,
                NotificationTarget::Queue,
                "Adopted by Tsundoku",
                "a.zip",
            )
            .with_tone(NotificationTone::Success),
        );
        let adopted = stack.push(
            t0 + Duration::from_millis(450),
            NotificationInput::info(
                NotificationKind::BrowserAdopted,
                NotificationTarget::Queue,
                "Adopted by Tsundoku",
                "b.zip",
            )
            .with_tone(NotificationTone::Success),
        );
        assert_eq!(adopted.len(), 3);
        assert_eq!(adopted[2].count, 2);
        assert_eq!(adopted[2].body, "2 downloads adopted from your browser.");

        // ExtensionNotice stacks on distinct titles and coalesces only when titles match.
        stack.push(
            t0 + Duration::from_millis(500),
            NotificationInput::info(
                NotificationKind::ExtensionNotice,
                NotificationTarget::Pending,
                "DRM protected (Widevine)",
                "Movie",
            )
            .with_tone(NotificationTone::Warning),
        );
        let distinct = stack.push(
            t0 + Duration::from_millis(600),
            NotificationInput::info(
                NotificationKind::ExtensionNotice,
                NotificationTarget::Queue,
                "Left to the browser",
                "page.zip (HTML page)",
            )
            .with_tone(NotificationTone::Warning),
        );
        assert_eq!(distinct.len(), 5);
        let same_title = stack.push(
            t0 + Duration::from_millis(700),
            NotificationInput::info(
                NotificationKind::ExtensionNotice,
                NotificationTarget::Queue,
                "Left to the browser",
                "other.zip (410 Gone)",
            )
            .with_tone(NotificationTone::Warning),
        );
        assert_eq!(same_title.len(), 5);
        assert_eq!(same_title[4].title, "Left to the browser");
        assert_eq!(same_title[4].count, 2);
    }
}
