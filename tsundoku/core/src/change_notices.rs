//! Change notices for a list the UI shows (the pending links, the torrents) that changes in bursts: one goes out at
//! once when the last went out a while ago, else one is sent once that while is up, with the list as it is then, so
//! thousands of changes send a few notices.

use std::sync::{Condvar, Mutex, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant};

use crate::sync::lock;

/// How long the thread sending notices left for later sleeps when none is due, before it looks whether its list still
/// exists.
const IDLE_WAIT: Duration = Duration::from_secs(1);

/// When the last notice went out, and whether one is due once the gap is up.
#[derive(Default)]
pub(crate) struct ChangeNotices {
    sent: Mutex<Sent>,
    /// Wakes the thread that sends a notice once its gap is up.
    due_now: Condvar,
}

#[derive(Default)]
struct Sent {
    last: Option<Instant>,
    due: bool,
}

impl ChangeNotices {
    /// Whether a notice goes out now: when the last went out at least `gap` ago, which it then counts as sent. Else one
    /// is due once the gap is up, which `send_due` sends.
    pub fn send_now(&self, gap: Duration) -> bool {
        let mut sent = lock(&self.sent);
        let now = Instant::now();
        if sent.last.is_some_and(|last| now.duration_since(last) < gap) {
            if !sent.due {
                sent.due = true;
                self.due_now.notify_all();
            }
            return false;
        }
        sent.last = Some(now);
        sent.due = false;
        true
    }
}

/// Sends the notices `send_now` left for later, once their gap is up, while `owner` exists: run on a thread of its own.
/// `notices` gives the owner's notices, `gap` the gap for the list as it is now and `send` sends one.
pub(crate) fn send_due<T>(
    owner: &Weak<T>,
    notices: fn(&T) -> &ChangeNotices,
    gap: fn(&T) -> Duration,
    send: fn(&T),
) {
    while let Some(list) = owner.upgrade() {
        let gap = gap(&list);
        let changes = notices(&list);
        let mut sent = lock(&changes.sent);
        if !sent.due {
            drop(
                changes
                    .due_now
                    .wait_timeout(sent, IDLE_WAIT)
                    .unwrap_or_else(PoisonError::into_inner),
            );
            continue;
        }
        let since = sent.last.map_or(gap, |last| last.elapsed());
        if since < gap {
            drop(sent);
            drop(list);
            thread::sleep(gap - since);
            continue;
        }
        sent.due = false;
        sent.last = Some(Instant::now());
        drop(sent);
        send(&list);
    }
}
