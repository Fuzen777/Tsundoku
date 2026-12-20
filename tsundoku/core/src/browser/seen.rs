//! What the browser offered and what Tsundoku made of it: Settings → Browser's Seen in the Browser. Kept in memory only,
//! the latest `SEEN_KEPT`, and never written anywhere.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

use serde::Serialize;
use ts_rs::TS;

use super::look::{LeftReason, LookAnswer};
use super::offer::{Offer, OfferVia, host_of};

/// How many downloads the list keeps.
pub const SEEN_KEPT: usize = 200;

/// What Tsundoku made of a download the browser offered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum SeenVerdict {
    /// Tsundoku is asking the site.
    Looking,
    /// Strictly the file came, in time: Tsundoku would take it (Look mode).
    WouldTake,
    /// Tsundoku took the download into Downloads and cancelled the browser's copy.
    Taken,
    /// The browser finished first (race or refusal) and Tsundoku moved and recorded the file.
    Adopted,
    /// Already downloaded before: browser copy cancelled, row added Paused in Downloads.
    Duplicate {
        #[serde(rename = "downloadedAt")]
        #[ts(type = "number")]
        downloaded_at: i64,
    },
    /// Sent from the extension menu or popup to Pending or Torrents.
    Sent,
    /// The browser keeps it, and why.
    Left { reason: LeftReason },
}

/// What the browser did with the download afterwards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum BrowserOutcome {
    /// It finished, at this size.
    Finished {
        #[ts(type = "number | null")]
        size: Option<u64>,
    },
    /// The person cancelled it.
    Cancelled,
    /// It failed.
    Failed,
}

/// A download the browser offered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SeenDownload {
    /// The extension's ID for it.
    pub id: String,
    /// When it was offered, in milliseconds since 1970.
    #[ts(type = "number")]
    pub at: i64,
    /// Where the extension caught it; `None` for one it never offered (a form's answer).
    pub via: Option<OfferVia>,
    /// The site it came from: the page's host, else the file's.
    pub site: String,
    /// The file's name, as the browser gives it.
    pub name: String,
    /// The size the browser was told.
    #[ts(type = "number | null")]
    pub size: Option<u64>,
    /// Its type, as "application/zip"; empty when the browser didn't say.
    pub kind: String,
    /// Whether the address followed redirected to the file's.
    pub redirected: bool,
    pub verdict: SeenVerdict,
    /// How long Tsundoku's answer took to reach the extension, in milliseconds.
    #[ts(type = "number | null")]
    pub answered_in: Option<u64>,
    /// What the browser did with it afterwards, once it's known.
    pub browser: Option<BrowserOutcome>,
}

/// In-memory-only offer metadata kept alongside a `SeenDownload` so Settings → Browser → Seen in the Browser
/// can explain rule matches without storing URLs on disk or exposing them in `SeenDownload`.
#[derive(Debug, Clone)]
pub struct SeenRuleContext {
    pub url: String,
    pub page: Option<String>,
    pub first_url: Option<String>,
    pub name: String,
    pub size: Option<u64>,
    pub kind: String,
    pub is_torrent: bool,
}

impl SeenRuleContext {
    fn from_offer(offer: &Offer, size: Option<u64>) -> Self {
        Self {
            url: offer.url.clone(),
            page: offer.page.clone(),
            first_url: offer.first_url.clone(),
            name: offer.name.clone(),
            size: size.or(offer.size),
            kind: offer.kind.clone(),
            is_torrent: offer.is_torrent()
                || is_torrent_url_or_name(&offer.url, &offer.name, &offer.kind),
        }
    }
}

fn is_torrent_url_or_name(url: &str, name: &str, kind: &str) -> bool {
    kind.split(';')
        .next()
        .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("application/x-bittorrent"))
        || url.to_ascii_lowercase().starts_with("magnet:")
        || name.to_ascii_lowercase().ends_with(".torrent")
        || url
            .split(['?', '#'])
            .next()
            .is_some_and(|base| base.to_ascii_lowercase().ends_with(".torrent"))
}

struct Entry {
    shown: SeenDownload,
    /// The extension said what came of it: a look ending after that doesn't change the verdict.
    decided: bool,
    /// In-memory URL/page/size context for Explain Rule Match (never serialized or logged).
    context: Option<SeenRuleContext>,
}

/// The list, newest last inside, at most `SEEN_KEPT`.
#[derive(Default)]
pub struct SeenList {
    entries: Mutex<VecDeque<Entry>>,
}

impl SeenList {
    /// Notes a download offered, being looked at.
    pub fn offered(&self, offer: &Offer, at: i64) -> SeenDownload {
        let context = SeenRuleContext::from_offer(offer, None);
        self.add_with_decided(
            SeenDownload {
                id: offer.id.clone(),
                at,
                via: Some(offer.via),
                site: offer.site(),
                name: offer.name.clone(),
                size: offer.size,
                kind: offer.kind.clone(),
                redirected: offer.redirected(),
                verdict: SeenVerdict::Looking,
                answered_in: None,
                browser: None,
            },
            false,
            Some(context),
        )
    }

    /// Notes an offered download that Tsundoku immediately left to the browser (e.g. `LeftReason::PickedFolder`).
    pub fn left_offer(&self, offer: &Offer, reason: LeftReason, at: i64) -> SeenDownload {
        let context = SeenRuleContext::from_offer(offer, None);
        self.add_with_decided(
            SeenDownload {
                id: offer.id.clone(),
                at,
                via: Some(offer.via),
                site: offer.site(),
                name: offer.name.clone(),
                size: offer.size,
                kind: offer.kind.clone(),
                redirected: offer.redirected(),
                verdict: SeenVerdict::Left { reason },
                answered_in: Some(0),
                browser: None,
            },
            true,
            Some(context),
        )
    }

    /// Notes a magnet link handed directly to Torrents from the browser.
    pub fn taken_magnet(
        &self,
        id: String,
        page_or_url: &str,
        name: String,
        at: i64,
    ) -> SeenDownload {
        let is_magnet = page_or_url.to_ascii_lowercase().starts_with("magnet:");
        let context = SeenRuleContext {
            url: page_or_url.to_owned(),
            page: (!is_magnet).then(|| page_or_url.to_owned()),
            first_url: None,
            name: name.clone(),
            size: None,
            kind: "application/x-bittorrent".to_owned(),
            is_torrent: true,
        };
        self.add_with_decided(
            SeenDownload {
                id,
                at,
                via: None,
                site: host_of(page_or_url).unwrap_or_default(),
                name,
                size: None,
                kind: "application/x-bittorrent".to_owned(),
                redirected: false,
                verdict: SeenVerdict::Taken,
                answered_in: Some(0),
                browser: None,
            },
            true,
            Some(context),
        )
    }

    /// Notes a download the extension doesn't offer (`LeftReason::Form`).
    pub fn not_offered(
        &self,
        id: String,
        url: &str,
        name: String,
        reason: LeftReason,
        at: i64,
    ) -> SeenDownload {
        let context = SeenRuleContext {
            url: url.to_owned(),
            page: None,
            first_url: None,
            name: name.clone(),
            size: None,
            kind: String::new(),
            is_torrent: is_torrent_url_or_name(url, &name, ""),
        };
        self.add_with_decided(
            SeenDownload {
                id,
                at,
                via: None,
                site: host_of(url).unwrap_or_default(),
                name,
                size: None,
                kind: String::new(),
                redirected: false,
                verdict: SeenVerdict::Left { reason },
                answered_in: None,
                browser: None,
            },
            false,
            Some(context),
        )
    }

    /// Notes what the look found, unless the extension already gave up on it.
    pub fn looked(&self, id: &str, answer: &LookAnswer) -> Option<SeenDownload> {
        self.change(id, |entry| {
            if let LookAnswer::File { size } = answer
                && let Some(context) = &mut entry.context
            {
                context.size = Some(*size);
            }
            if entry.decided {
                return;
            }
            entry.shown.verdict = match answer {
                LookAnswer::File { .. } => SeenVerdict::WouldTake,
                LookAnswer::Left(reason) => SeenVerdict::Left {
                    reason: reason.clone(),
                },
            };
        })
    }

    /// Notes the extension's word: how long Tsundoku's answer took to reach it (or `None` when it didn't in time),
    /// against `hold_ms` (3 s direct, 6 s redirected), and whether the browser's copy was cancelled (`taken`).
    pub fn decided(
        &self,
        id: &str,
        answered_in: Option<u64>,
        hold_ms: u64,
        taken: bool,
    ) -> Option<SeenDownload> {
        self.change(id, |entry| {
            entry.decided = true;
            entry.shown.answered_in = answered_in;
            if matches!(
                entry.shown.verdict,
                SeenVerdict::Adopted | SeenVerdict::Duplicate { .. } | SeenVerdict::Sent
            ) {
                return;
            }
            if taken {
                entry.shown.verdict = SeenVerdict::Taken;
                return;
            }
            match answered_in {
                None => {
                    entry.shown.verdict = SeenVerdict::Left {
                        reason: LeftReason::NoReply,
                    };
                }
                Some(ms) if ms > hold_ms && entry.shown.verdict == SeenVerdict::WouldTake => {
                    entry.shown.verdict = SeenVerdict::Left {
                        reason: LeftReason::Late { ms },
                    };
                }
                Some(_) => {}
            }
        })
    }

    /// Notes that Tsundoku adopted a file the browser finished.
    pub fn adopted(&self, id: &str) -> Option<SeenDownload> {
        self.change(id, |entry| {
            entry.decided = true;
            entry.shown.verdict = SeenVerdict::Adopted;
        })
    }

    /// Notes that Tsundoku caught a duplicate download already in History, cancelling the browser's copy and sending
    /// it to Pending.
    pub fn duplicate(
        &self,
        offer: &Offer,
        size: Option<u64>,
        downloaded_at: i64,
        at: i64,
    ) -> SeenDownload {
        let context = SeenRuleContext::from_offer(offer, size);
        self.add_with_decided(
            SeenDownload {
                id: offer.id.clone(),
                at,
                via: Some(offer.via),
                site: offer.site(),
                name: offer.name.clone(),
                size: size.or(offer.size),
                kind: offer.kind.clone(),
                redirected: offer.redirected(),
                verdict: SeenVerdict::Duplicate { downloaded_at },
                answered_in: Some(0),
                browser: None,
            },
            true,
            Some(context),
        )
    }

    /// Notes a link sent straight to Pending or Torrents via the extension context menu or popup.
    pub fn sent_link(&self, id: String, url: &str, name: String, at: i64) -> SeenDownload {
        let context = SeenRuleContext {
            url: url.to_owned(),
            page: None,
            first_url: None,
            name: name.clone(),
            size: None,
            kind: String::new(),
            is_torrent: is_torrent_url_or_name(url, &name, ""),
        };
        self.add_with_decided(
            SeenDownload {
                id,
                at,
                via: None,
                site: host_of(url).unwrap_or_default(),
                name,
                size: None,
                kind: String::new(),
                redirected: false,
                verdict: SeenVerdict::Sent,
                answered_in: Some(0),
                browser: None,
            },
            true,
            Some(context),
        )
    }

    /// Notes a download left to the browser by `Alt+click`.
    #[allow(clippy::too_many_arguments)]
    pub fn bypassed(
        &self,
        id: String,
        url: &str,
        page: Option<&str>,
        name: String,
        size: Option<u64>,
        kind: String,
        at: i64,
    ) -> SeenDownload {
        let site = page
            .and_then(host_of)
            .or_else(|| host_of(url))
            .unwrap_or_default();
        let context = SeenRuleContext {
            url: url.to_owned(),
            page: page.map(str::to_owned),
            first_url: None,
            name: name.clone(),
            size,
            kind: kind.clone(),
            is_torrent: is_torrent_url_or_name(url, &name, &kind),
        };
        self.add_with_decided(
            SeenDownload {
                id,
                at,
                via: None,
                site,
                name,
                size,
                kind,
                redirected: false,
                verdict: SeenVerdict::Left {
                    reason: LeftReason::Bypassed,
                },
                answered_in: Some(0),
                browser: None,
            },
            true,
            Some(context),
        )
    }

    /// Clears the in-memory list of downloads seen from the browser.
    pub fn clear(&self) {
        self.lock().clear();
    }

    /// Notes what the browser did with it.
    pub fn browser_ended(&self, id: &str, outcome: BrowserOutcome) -> Option<SeenDownload> {
        self.change(id, |entry| {
            if let BrowserOutcome::Finished { size: Some(size) } = &outcome
                && let Some(context) = &mut entry.context
            {
                context.size = Some(*size);
            }
            entry.shown.browser = Some(outcome);
        })
    }

    /// Returns the `SeenDownload` and retained in-memory offer context for `id`, if still kept.
    pub fn rule_context(&self, id: &str) -> Option<(SeenDownload, SeenRuleContext)> {
        self.lock()
            .iter()
            .rev()
            .find(|entry| entry.shown.id == id)
            .and_then(|entry| Some((entry.shown.clone(), entry.context.clone()?)))
    }

    /// The downloads, newest first.
    pub fn list(&self) -> Vec<SeenDownload> {
        self.lock()
            .iter()
            .rev()
            .map(|entry| entry.shown.clone())
            .collect()
    }

    fn add_with_decided(
        &self,
        shown: SeenDownload,
        decided: bool,
        context: Option<SeenRuleContext>,
    ) -> SeenDownload {
        let mut entries = self.lock();
        // The same download offered again (the extension restarted) replaces the first.
        entries.retain(|entry| entry.shown.id != shown.id);
        entries.push_back(Entry {
            shown: shown.clone(),
            decided,
            context,
        });
        while entries.len() > SEEN_KEPT {
            entries.pop_front();
        }
        shown
    }

    fn change(&self, id: &str, how: impl FnOnce(&mut Entry)) -> Option<SeenDownload> {
        let mut entries = self.lock();
        let entry = entries
            .iter_mut()
            .rev()
            .find(|entry| entry.shown.id == id)?;
        how(entry);
        Some(entry.shown.clone())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, VecDeque<Entry>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browser::SentHeader;

    fn offer(id: &str) -> Offer {
        Offer {
            id: id.to_owned(),
            via: OfferVia::Headers,
            url: "https://files.example.com/a.zip".to_owned(),
            first_url: Some("https://www.example.com/get".to_owned()),
            page: Some("https://www.example.com/post".to_owned()),
            name: "a.zip".to_owned(),
            size: Some(10),
            kind: "application/zip".to_owned(),
            why: "attachment".to_owned(),
            frame: None,
            store_id: None,
            path: None,
            download_id: None,
            skip_duplicate: false,
            headers: vec![SentHeader {
                name: "Cookie".to_owned(),
                value: "secret".to_owned(),
            }],
        }
    }

    #[test]
    fn follows_a_download_from_offer_to_its_end() {
        let seen = SeenList::default();
        let first = seen.offered(&offer("o1"), 1000);
        assert_eq!(first.verdict, SeenVerdict::Looking);
        assert_eq!(first.site, "example.com");
        assert!(first.redirected);

        let looked = seen.looked("o1", &LookAnswer::File { size: 10 }).unwrap();
        assert_eq!(looked.verdict, SeenVerdict::WouldTake);
        let decided = seen.decided("o1", Some(120), 3000, false).unwrap();
        assert_eq!(decided.verdict, SeenVerdict::WouldTake);
        assert_eq!(decided.answered_in, Some(120));
        let ended = seen
            .browser_ended("o1", BrowserOutcome::Finished { size: Some(10) })
            .unwrap();
        assert_eq!(
            ended.browser,
            Some(BrowserOutcome::Finished { size: Some(10) })
        );
        assert_eq!(seen.looked("unknown", &LookAnswer::File { size: 1 }), None);
        let shown = format!("{:?}", seen.list());
        assert!(!shown.contains("secret"), "{shown}");
    }

    #[test]
    fn an_answer_too_late_or_missing_leaves_it() {
        let seen = SeenList::default();
        seen.offered(&offer("late"), 1);
        seen.looked("late", &LookAnswer::File { size: 10 });
        assert_eq!(
            seen.decided("late", Some(4200), 3000, false)
                .unwrap()
                .verdict,
            SeenVerdict::Left {
                reason: LeftReason::Late { ms: 4200 }
            }
        );
        // Redirected downloads allow a 6 s hold.
        seen.offered(&offer("redirected"), 1);
        seen.looked("redirected", &LookAnswer::File { size: 10 });
        assert_eq!(
            seen.decided("redirected", Some(4200), 6000, true)
                .unwrap()
                .verdict,
            SeenVerdict::Taken
        );

        // A refusal stays the reason, however long it took.
        seen.offered(&offer("refused"), 2);
        seen.looked(
            "refused",
            &LookAnswer::Left(LeftReason::Refused { status: 410 }),
        );
        assert_eq!(
            seen.decided("refused", Some(5000), 3000, false)
                .unwrap()
                .verdict,
            SeenVerdict::Left {
                reason: LeftReason::Refused { status: 410 }
            }
        );

        // Adopted updates the verdict even after a refusal.
        assert_eq!(
            seen.adopted("refused").unwrap().verdict,
            SeenVerdict::Adopted
        );

        // The extension gave up before the look ended: the look's answer comes too late to count.
        seen.offered(&offer("gave-up"), 3);
        seen.decided("gave-up", None, 3000, false);
        assert_eq!(
            seen.looked("gave-up", &LookAnswer::File { size: 10 })
                .unwrap()
                .verdict,
            SeenVerdict::Left {
                reason: LeftReason::NoReply
            }
        );
        let ids: Vec<String> = seen
            .list()
            .into_iter()
            .map(|download| download.id)
            .collect();
        assert_eq!(
            ids,
            ["gave-up", "refused", "redirected", "late"],
            "newest first"
        );
    }

    #[test]
    fn keeps_the_latest_only() {
        let seen = SeenList::default();
        for count in 0..SEEN_KEPT + 5 {
            seen.offered(&offer(&format!("o{count}")), count as i64);
        }
        let list = seen.list();
        assert_eq!(list.len(), SEEN_KEPT);
        assert_eq!(list[0].id, format!("o{}", SEEN_KEPT + 4));
        assert_eq!(list[SEEN_KEPT - 1].id, "o5");
        // Offered again, it's one entry, now the newest.
        seen.offered(&offer("o10"), 9999);
        assert_eq!(seen.list().len(), SEEN_KEPT);
        assert_eq!(seen.list()[0].id, "o10");

        let form = seen.not_offered(
            "f1".to_owned(),
            "https://www.example.org/send",
            "answer.pdf".to_owned(),
            LeftReason::Form {
                method: "POST".to_owned(),
            },
            10_000,
        );
        assert_eq!(form.site, "example.org");
        assert_eq!(form.via, None);

        let dup = seen.duplicate(&offer("d1"), Some(256), 555, 11_000);
        assert_eq!(dup.verdict, SeenVerdict::Duplicate { downloaded_at: 555 });
        assert_eq!(dup.size, Some(256));
        assert_eq!(
            seen.decided("d1", Some(10), 3000, true).unwrap().verdict,
            SeenVerdict::Duplicate { downloaded_at: 555 },
            "decided preserves Duplicate"
        );

        let sent = seen.sent_link(
            "s1".to_owned(),
            "https://www.example.com/watch",
            "watch".to_owned(),
            12_000,
        );
        assert_eq!(sent.verdict, SeenVerdict::Sent);

        seen.clear();
        assert!(seen.list().is_empty());
    }

    #[test]
    fn preserves_two_phase_late_take_picked_folder_timeout_and_adopted() {
        let seen = SeenList::default();

        // Phase 2 late take (> 3s Phase 1 hold, <= 30s LATE_TAKE_MS) resolves as Taken.
        seen.offered(&offer("late-take"), 100);
        seen.looked("late-take", &LookAnswer::File { size: 10 });
        assert_eq!(
            seen.decided("late-take", Some(4500), 30_000, true)
                .unwrap()
                .verdict,
            SeenVerdict::Taken
        );

        // Picked folder discovered in Phase 2 records Left(PickedFolder).
        seen.offered(&offer("picked-late"), 200);
        seen.looked("picked-late", &LookAnswer::Left(LeftReason::PickedFolder));
        assert_eq!(
            seen.decided("picked-late", Some(4500), 30_000, false)
                .unwrap()
                .verdict,
            SeenVerdict::Left {
                reason: LeftReason::PickedFolder
            }
        );

        // 25s server stall reports Left(NoAnswer) when answered inside 30s LATE_TAKE_MS window.
        seen.offered(&offer("stalled"), 300);
        seen.looked("stalled", &LookAnswer::Left(LeftReason::NoAnswer));
        assert_eq!(
            seen.decided("stalled", Some(25_050), 30_000, false)
                .unwrap()
                .verdict,
            SeenVerdict::Left {
                reason: LeftReason::NoAnswer
            }
        );

        // Decided arriving after Adopted never overwrites Adopted.
        seen.offered(&offer("already-adopted"), 400);
        seen.adopted("already-adopted");
        assert_eq!(
            seen.decided("already-adopted", Some(4500), 30_000, false)
                .unwrap()
                .verdict,
            SeenVerdict::Adopted
        );
    }
}
