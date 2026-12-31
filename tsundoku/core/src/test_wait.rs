//! Waiting, in tests, for something another thread does.

use std::thread;
use std::time::{Duration, Instant};

/// How long a test waits before it fails. Far more than anything it waits for takes, as threads may get no time for
/// seconds on a busy PC: a test only ever waits this long when what it waits for never comes.
const LIMIT: Duration = Duration::from_secs(30);

/// Waits until `condition` holds, and fails the test, saying `what` it waited for, when it never does.
#[track_caller]
pub(crate) fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
    let started = Instant::now();
    while !condition() {
        assert!(started.elapsed() < LIMIT, "timed out waiting until {what}");
        thread::sleep(Duration::from_millis(5));
    }
}
