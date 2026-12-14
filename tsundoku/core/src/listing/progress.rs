//! Granular progress emitted while reading channels, playlists, and accounts (`TSUN-032`), reused across the
//! preview card, Refresh, Watched checks, and future Pre-Fetch (`@TSUN-011`).

use serde::Serialize;
use ts_rs::TS;

use crate::gallery;
use crate::listing::x_media;
use crate::local_time;
use crate::site_limits;

/// Structured progress updates while reading a listing or checking a watched source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum ListingProgress {
    Connecting,
    ReadingProfile,
    ReadingPage {
        page: u32,
        total_pages: Option<u32>,
        approximate: bool,
        items: Option<u32>,
        total_items: Option<u32>,
    },
    ReadingItems {
        items: u32,
        total: Option<u32>,
    },
    Waiting {
        site: Option<String>,
        seconds: Option<u32>,
        #[ts(type = "number | null")]
        until: Option<i64>,
        fraction_num: Option<u32>,
        fraction_den: Option<u32>,
    },
}

/// Parses live yt-dlp stderr lines while reading a channel or playlist into `ListingProgress`.
pub struct YtDlpTracker {
    total_items: Option<u32>,
    est_pages: Option<u32>,
    saw_progress: bool,
    current_page: u32,
}

impl YtDlpTracker {
    pub fn new(target_items: Option<u32>, est_pages: Option<u32>) -> Self {
        Self {
            total_items: target_items,
            est_pages,
            saw_progress: false,
            current_page: 0,
        }
    }

    pub fn feed(&mut self, line: &str) -> Option<ListingProgress> {
        if let Some((items, total)) = parse_downloading_item(line) {
            self.saw_progress = true;
            self.total_items = Some(total);
            return Some(ListingProgress::ReadingItems {
                items,
                total: Some(total),
            });
        }
        if let Some(page) = parse_page_number(line) {
            self.saw_progress = true;
            self.current_page = page;
            return Some(ListingProgress::ReadingPage {
                page,
                total_pages: self.est_pages.map(|total| total.max(page)),
                approximate: self.est_pages.is_some(),
                items: None,
                total_items: self.total_items,
            });
        }
        if let Some(total) = parse_downloading_total_items(line) {
            self.total_items = Some(total);
            if !self.saw_progress {
                self.saw_progress = true;
                return Some(ListingProgress::ReadingItems {
                    items: 0,
                    total: Some(total),
                });
            }
            return None;
        }
        if !self.saw_progress && line.contains("Downloading webpage") {
            return Some(ListingProgress::ReadingProfile);
        }
        None
    }
}

/// Parses live gallery-dl `--verbose` stderr lines (Instagram, Pixiv) into `ListingProgress`.
pub struct GalleryTracker {
    site: String,
    page_size: u32,
    target_items: u32,
    est_pages: Option<u32>,
    start_page: u32,
    page: u32,
    start_items: u32,
    waiting: bool,
}

impl GalleryTracker {
    pub fn new(site: impl Into<String>, page_size: u32, target_items: u32) -> Self {
        Self::with_offset(site, page_size, target_items, 0, 0)
    }

    pub fn with_offset(
        site: impl Into<String>,
        page_size: u32,
        target_items: u32,
        start_page: u32,
        start_items: u32,
    ) -> Self {
        let page_size = page_size.max(1);
        let est_pages = (target_items > 0).then(|| target_items.div_ceil(page_size).max(1));
        Self {
            site: site.into(),
            page_size,
            target_items,
            est_pages,
            start_page,
            page: start_page,
            start_items,
            waiting: false,
        }
    }

    pub fn feed(&mut self, line: &str) -> Option<ListingProgress> {
        if let Some(time_of_day) = gallery::waits_until(line) {
            self.waiting = true;
            return Some(ListingProgress::Waiting {
                site: Some(self.site.clone()),
                seconds: None,
                until: Some(local_time::next(time_of_day, x_media::WINDOW)),
                fraction_num: (self.page > 0).then_some(self.page),
                fraction_den: self.est_pages,
            });
        }
        if let Some(secs) = gallery::sleep_seconds(line) {
            self.waiting = true;
            return Some(ListingProgress::Waiting {
                site: Some(self.site.clone()),
                seconds: Some(secs),
                until: Some(site_limits::now_ms() + i64::from(secs) * 1000),
                fraction_num: (self.page > 0).then_some(self.page),
                fraction_den: self.est_pages,
            });
        }
        if is_gallery_page_advance(line) {
            self.waiting = false;
            self.page = self.page.saturating_add(1);
            return Some(self.current_page_progress());
        }
        if self.waiting {
            self.waiting = false;
            if self.page > 0 {
                return Some(self.current_page_progress());
            }
            return Some(ListingProgress::ReadingProfile);
        }
        None
    }

    fn current_page_progress(&self) -> ListingProgress {
        let total_pages = self.est_pages.map(|total| total.max(self.page));
        let est_items = self.start_items.saturating_add(
            self.page
                .saturating_sub(self.start_page)
                .saturating_sub(1)
                .saturating_mul(self.page_size),
        );
        let clamped_items = if self.target_items > 0 {
            est_items.min(self.target_items)
        } else {
            est_items
        };
        ListingProgress::ReadingPage {
            page: self.page,
            total_pages,
            approximate: self.est_pages.is_some(),
            items: (self.target_items > 0 || self.start_items > 0).then_some(clamped_items),
            total_items: (self.target_items > 0).then_some(self.target_items),
        }
    }
}

pub(crate) fn is_valid_cursor_line(line: &str) -> bool {
    let Some((_, cursor)) = line.split_once("[debug] Cursor: ") else {
        return false;
    };
    let cursor = cursor.trim();
    !cursor.is_empty() && cursor != "None"
}

fn is_gallery_page_advance(line: &str) -> bool {
    if is_valid_cursor_line(line) {
        return true;
    }
    if line.contains("app-api.pixiv.net") && line.contains("\"GET /v") && line.contains(" 200 ") {
        return line.contains("illusts")
            || line.contains("follow")
            || line.contains("search")
            || line.contains("bookmarks")
            || line.contains("novels");
    }
    false
}

fn parse_downloading_item(line: &str) -> Option<(u32, u32)> {
    let (_, rest) = line.split_once("Downloading item ")?;
    let mut parts = rest.split_whitespace();
    let item = parts.next()?.parse::<u32>().ok()?;
    if parts.next()? != "of" {
        return None;
    }
    let total = parts
        .next()?
        .trim_end_matches(|c: char| !c.is_ascii_digit())
        .parse::<u32>()
        .ok()?;
    Some((item, total))
}

fn parse_downloading_total_items(line: &str) -> Option<u32> {
    let (_, rest) = line.split_once(": Downloading ")?;
    let mut parts = rest.split_whitespace();
    let count = parts.next()?.parse::<u32>().ok()?;
    let word = parts.next()?;
    if word.starts_with("item") && parts.next() == Some("of") {
        Some(count)
    } else {
        None
    }
}

fn parse_page_number(line: &str) -> Option<u32> {
    let rest = line
        .split_once("Downloading API JSON page ")
        .or_else(|| line.split_once("Downloading page "))?
        .1;
    let digits: String = rest
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<u32>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ytdlp_tracker_parses_profile_pages_and_items() {
        let mut tracker = YtDlpTracker::new(Some(50), Some(2));
        assert_eq!(
            tracker.feed("[youtube:tab] @NASA: Downloading webpage"),
            Some(ListingProgress::ReadingProfile)
        );
        assert_eq!(
            tracker.feed("[youtube:tab] Downloading API JSON page 1"),
            Some(ListingProgress::ReadingPage {
                page: 1,
                total_pages: Some(2),
                approximate: true,
                items: None,
                total_items: Some(50),
            })
        );
        // Once progress started, duplicate webpage messages don't regress to ReadingProfile.
        assert_eq!(tracker.feed("[youtube:tab] Downloading webpage"), None);
        assert_eq!(
            tracker.feed("[youtube:tab] UC123: Downloading 42 items of 50"),
            None
        );
        assert_eq!(
            tracker.feed("[download] Downloading item 17 of 42"),
            Some(ListingProgress::ReadingItems {
                items: 17,
                total: Some(42),
            })
        );
    }

    #[test]
    fn ytdlp_tracker_emits_initial_total_before_pages() {
        let mut tracker = YtDlpTracker::new(None, None);
        assert_eq!(
            tracker.feed("[youtube:tab] PL123: Downloading 120 items of 120"),
            Some(ListingProgress::ReadingItems {
                items: 0,
                total: Some(120),
            })
        );
        assert_eq!(
            tracker.feed("[youtube:tab] Downloading page 2"),
            Some(ListingProgress::ReadingPage {
                page: 2,
                total_pages: None,
                approximate: false,
                items: None,
                total_items: Some(120),
            })
        );
    }

    #[test]
    fn gallery_tracker_parses_instagram_pages_and_sleeps() {
        let mut tracker = GalleryTracker::new("Instagram", 12, 50);
        assert_eq!(
            tracker.feed("[instagram][debug] Cursor: QVFD_page_1"),
            Some(ListingProgress::ReadingPage {
                page: 1,
                total_pages: Some(5),
                approximate: true,
                items: Some(0),
                total_items: Some(50),
            })
        );
        let wait = tracker.feed("[instagram][debug] Sleeping 8.2 seconds (request)");
        assert!(matches!(
            wait,
            Some(ListingProgress::Waiting {
                site: Some(ref site),
                seconds: Some(9),
                until: Some(_),
                fraction_num: Some(1),
                fraction_den: Some(5),
            }) if site == "Instagram"
        ));
        assert_eq!(
            tracker.feed("[instagram][debug] Cursor: None"),
            Some(ListingProgress::ReadingPage {
                page: 1,
                total_pages: Some(5),
                approximate: true,
                items: Some(0),
                total_items: Some(50),
            }),
            "non-wait line after Waiting resumes page display without advancing page on Cursor: None"
        );
        assert_eq!(
            tracker.feed("[instagram][debug] Cursor: QVFD_page_2"),
            Some(ListingProgress::ReadingPage {
                page: 2,
                total_pages: Some(5),
                approximate: true,
                items: Some(12),
                total_items: Some(50),
            })
        );
    }

    #[test]
    fn gallery_tracker_parses_pixiv_and_x_rate_limit() {
        let mut pixiv = GalleryTracker::new("Pixiv", 30, 50);
        assert_eq!(
            pixiv.feed(
                "[urllib3.connectionpool][debug] https://app-api.pixiv.net:443 \"GET /v1/user/illusts?user_id=1 HTTP/1.1\" 200 None"
            ),
            Some(ListingProgress::ReadingPage {
                page: 1,
                total_pages: Some(2),
                approximate: true,
                items: Some(0),
                total_items: Some(50),
            })
        );

        let mut x = GalleryTracker::new("X", 25, 50);
        let limited = x.feed("[twitter][info] Waiting for 14 minutes until 01:12:17 (rate limit)");
        assert!(matches!(
            limited,
            Some(ListingProgress::Waiting {
                site: Some(ref site),
                seconds: None,
                until: Some(_),
                fraction_num: None,
                fraction_den: Some(2),
            }) if site == "X"
        ));
        assert_eq!(
            x.feed("[twitter][debug] resuming"),
            Some(ListingProgress::ReadingProfile)
        );
    }

    #[test]
    fn gallery_tracker_with_offset_continues_page_and_item_counts() {
        let mut batch2 = GalleryTracker::with_offset("Instagram", 12, 48, 2, 24);
        assert_eq!(
            batch2.feed("[instagram][debug] Cursor: QVFD_page_3"),
            Some(ListingProgress::ReadingPage {
                page: 3,
                total_pages: Some(4),
                approximate: true,
                items: Some(24),
                total_items: Some(48),
            })
        );
        assert_eq!(
            batch2.feed("[instagram][debug] Cursor: QVFD_page_4"),
            Some(ListingProgress::ReadingPage {
                page: 4,
                total_pages: Some(4),
                approximate: true,
                items: Some(36),
                total_items: Some(48),
            })
        );
    }
}
