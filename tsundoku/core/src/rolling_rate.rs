//! A speed measured over the last moment and a half, as Task Manager and network monitors show it: the bytes a
//! counter grew by within that window, divided by the time they took. It follows a transfer closely without jumping
//! about from one sample to the next, and falls to nothing once the counter stops growing for a whole window.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How far back a speed looks.
pub const WINDOW: Duration = Duration::from_millis(1_500);
/// The least time two samples must span before a speed is given, so the first two samples, taken close together,
/// don't give a wild one.
const LEAST_SPAN: Duration = Duration::from_millis(400);

/// The samples of a counter that only grows (bytes written, received, sent), and the speed they give.
#[derive(Debug, Default, Clone)]
pub struct RollingRate {
    samples: VecDeque<(Instant, u64)>,
}

impl RollingRate {
    pub fn new() -> Self {
        Self::default()
    }

    /// Notes the counter's total at `now`. A total below the last one (a counter that started over) starts afresh.
    pub fn sample(&mut self, now: Instant, total: u64) {
        if self.samples.back().is_some_and(|&(_, last)| total < last) {
            self.samples.clear();
        }
        self.samples.push_back((now, total));
        // Keep one sample at or before the window's start, so the window is always covered whole.
        while self.samples.len() > 2
            && self
                .samples
                .get(1)
                .is_some_and(|&(at, _)| now.saturating_duration_since(at) >= WINDOW)
        {
            self.samples.pop_front();
        }
    }

    /// Bytes per second over the window ending with the last sample, or `None` until the samples span long enough.
    pub fn speed(&self) -> Option<f64> {
        let (&(first_at, first), &(last_at, last)) = (self.samples.front()?, self.samples.back()?);
        let span = last_at.saturating_duration_since(first_at);
        (span >= LEAST_SPAN).then(|| last.saturating_sub(first) as f64 / span.as_secs_f64())
    }

    /// Forgets every sample, as when a transfer starts again after a pause.
    pub fn clear(&mut self) {
        self.samples.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(count: u64) -> Duration {
        Duration::from_millis(count)
    }

    #[test]
    fn measures_over_the_last_window() {
        let start = Instant::now();
        let mut rate = RollingRate::new();
        rate.sample(start, 0);
        assert_eq!(rate.speed(), None);
        rate.sample(start + ms(200), 200);
        assert_eq!(rate.speed(), None, "too short a span to tell");
        rate.sample(start + ms(500), 500);
        assert_eq!(rate.speed(), Some(1_000.0));
        // A steady 1,000 B/s, then 4,000 B/s: the window forgets the slow start.
        for step in 1..=6 {
            rate.sample(start + ms(500 + step * 500), 500 + step * 2_000);
        }
        assert_eq!(rate.speed(), Some(4_000.0));
    }

    #[test]
    fn falls_to_nothing_once_the_counter_stops() {
        let start = Instant::now();
        let mut rate = RollingRate::new();
        for step in 0..=4 {
            rate.sample(start + ms(step * 500), step * 1_000);
        }
        assert_eq!(rate.speed(), Some(2_000.0));
        for step in 5..=8 {
            rate.sample(start + ms(step * 500), 4_000);
        }
        assert_eq!(rate.speed(), Some(0.0));
    }

    #[test]
    fn a_counter_that_starts_over_starts_afresh() {
        let start = Instant::now();
        let mut rate = RollingRate::new();
        rate.sample(start, 10_000);
        rate.sample(start + ms(500), 20_000);
        rate.sample(start + ms(1_000), 100);
        assert_eq!(rate.speed(), None);
        rate.sample(start + ms(1_500), 600);
        assert_eq!(rate.speed(), Some(1_000.0));
        rate.clear();
        assert_eq!(rate.speed(), None);
    }
}
