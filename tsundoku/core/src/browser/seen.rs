//! What the browser offered and what Tsundoku made of it: Settings → Browser's Seen in the Browser. Kept in memory only,
//! the latest `SEEN_KEPT`, and never written anywhere.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

use serde::Serialize;
use ts_rs::TS;

use super::look::{HOLD, LeftReason, LookAnswer};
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
    /// Strictly the file came, in time: Tsundoku would take it.
    WouldTake,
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

struct Entry {
    shown: SeenDownload,
    /// The extension said what came of it: a look ending after that doesn't change the verdict.
    decided: bool,
}

/// The list, newest last inside, at most `SEEN_KEPT`.
#[derive(Default)]
pub struct SeenList {
    entries: Mutex<VecDeque<Entry>>,
}

impl SeenList {
    /// Notes a download offered, being looked at.
    pub fn offered(&self, offer: &Offer, at: i64) -> SeenDownload {
        self.add(SeenDownload {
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
        })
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
        self.add(SeenDownload {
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
        })
    }

    /// Notes what the look found, unless the extension already gave up on it.
    pub fn looked(&self, id: &str, answer: &LookAnswer) -> Option<SeenDownload> {
        self.change(id, |entry| {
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

    /// Notes the extension's word: how long Tsundoku's answer took to reach it, or `None` when it didn't in time. An
    /// answer of the file that came after the hold is left to the browser, which would have gone on meanwhile.
    pub fn decided(&self, id: &str, answered_in: Option<u64>) -> Option<SeenDownload> {
        self.change(id, |entry| {
            entry.decided = true;
            entry.shown.answered_in = answered_in;
            let late = |ms: u64| ms > u64::try_from(HOLD.as_millis()).unwrap_or(u64::MAX);
            match answered_in {
                None => {
                    entry.shown.verdict = SeenVerdict::Left {
                        reason: LeftReason::NoReply,
                    };
                }
                Some(ms) if late(ms) && entry.shown.verdict == SeenVerdict::WouldTake => {
                    entry.shown.verdict = SeenVerdict::Left {
                        reason: LeftReason::Late { ms },
                    };
                }
                Some(_) => {}
            }
        })
    }

    /// Notes what the browser did with it.
    pub fn browser_ended(&self, id: &str, outcome: BrowserOutcome) -> Option<SeenDownload> {
        self.change(id, |entry| entry.shown.browser = Some(outcome))
    }

    /// The downloads, newest first.
    pub fn list(&self) -> Vec<SeenDownload> {
        self.lock()
            .iter()
            .rev()
            .map(|entry| entry.shown.clone())
            .collect()
    }

    fn add(&self, shown: SeenDownload) -> SeenDownload {
        let mut entries = self.lock();
        // The same download offered again (the extension restarted) replaces the first.
        entries.retain(|entry| entry.shown.id != shown.id);
        entries.push_back(Entry {
            shown: shown.clone(),
            decided: false,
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
        let decided = seen.decided("o1", Some(120)).unwrap();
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
            seen.decided("late", Some(4200)).unwrap().verdict,
            SeenVerdict::Left {
                reason: LeftReason::Late { ms: 4200 }
            }
        );

        // A refusal stays the reason, however long it took.
        seen.offered(&offer("refused"), 2);
        seen.looked(
            "refused",
            &LookAnswer::Left(LeftReason::Refused { status: 410 }),
        );
        assert_eq!(
            seen.decided("refused", Some(5000)).unwrap().verdict,
            SeenVerdict::Left {
                reason: LeftReason::Refused { status: 410 }
            }
        );

        // The extension gave up before the look ended: the look's answer comes too late to count.
        seen.offered(&offer("gave-up"), 3);
        seen.decided("gave-up", None);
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
        assert_eq!(ids, ["gave-up", "refused", "late"], "newest first");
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
    }
}
