//! Scheduling math for automatic Watched source checks: startup/wake settle delay, fixed hourly intervals and
//! daily local-clock slots, overdue calculation against `last_checked_at`, and PC sleep/wake jump detection.

use std::time::Duration;

use crate::settings::WatchedSchedule;

/// Delay after app launch or PC wake before running due scheduled checks.
pub const STARTUP_WAKE_SETTLE: Duration = Duration::from_secs(30);
/// Maximum sleep chunk so wall-clock wake jumps are noticed promptly.
pub(crate) const POLL_STEP: Duration = Duration::from_secs(30);
const DAY_SECS: i64 = 24 * 60 * 60;

/// Unix timestamp (seconds) of the most recent occurrence of local `hour:minute` at or before `now_unix_secs`.
pub fn last_daily_slot(now_unix_secs: i64, local_secs_of_day: u32, hour: u8, minute: u8) -> i64 {
    let target = i64::from(hour.min(23)) * 3600 + i64::from(minute.min(59)) * 60;
    let local = i64::from(local_secs_of_day % 86_400);
    if local >= target {
        now_unix_secs - (local - target)
    } else {
        now_unix_secs + (target - local) - DAY_SECS
    }
}

/// Unix timestamp (seconds) of the next occurrence of local `hour:minute` after `now_unix_secs`.
pub fn next_daily_slot(now_unix_secs: i64, local_secs_of_day: u32, hour: u8, minute: u8) -> i64 {
    last_daily_slot(now_unix_secs, local_secs_of_day, hour, minute) + DAY_SECS
}

/// Whether a source with `last_checked_at` (seconds since 1970) is due under `schedule`.
pub fn is_source_overdue(
    schedule: WatchedSchedule,
    last_checked_at: Option<i64>,
    now_unix_secs: i64,
    local_secs_of_day: u32,
) -> bool {
    match schedule.checked() {
        WatchedSchedule::Off => false,
        WatchedSchedule::Every { hours } => {
            let interval = i64::from(hours) * 3600;
            last_checked_at.is_none_or(|checked| checked.saturating_add(interval) <= now_unix_secs)
        }
        WatchedSchedule::Daily { hour, minute } => {
            let slot = last_daily_slot(now_unix_secs, local_secs_of_day, hour, minute);
            last_checked_at.is_none_or(|checked| checked < slot)
        }
    }
}

/// Earliest Unix timestamp (seconds) at which any of `last_checked_times` is next due, or `None` when the schedule
/// is off or no eligible sources exist.
pub fn next_check_at(
    schedule: WatchedSchedule,
    last_checked_times: impl IntoIterator<Item = Option<i64>>,
    now_unix_secs: i64,
    local_secs_of_day: u32,
) -> Option<i64> {
    match schedule.checked() {
        WatchedSchedule::Off => None,
        WatchedSchedule::Every { hours } => {
            let interval = i64::from(hours) * 3600;
            last_checked_times
                .into_iter()
                .map(|checked| {
                    checked.map_or(now_unix_secs, |time| {
                        time.saturating_add(interval).max(now_unix_secs)
                    })
                })
                .min()
        }
        WatchedSchedule::Daily { hour, minute } => {
            let slot = last_daily_slot(now_unix_secs, local_secs_of_day, hour, minute);
            let mut any_eligible = false;
            let mut any_overdue = false;
            for checked in last_checked_times {
                any_eligible = true;
                if checked.is_none_or(|time| time < slot) {
                    any_overdue = true;
                    break;
                }
            }
            if !any_eligible {
                None
            } else if any_overdue {
                Some(now_unix_secs)
            } else {
                Some(slot + DAY_SECS)
            }
        }
    }
}

/// Returns `true` when wall-clock time jumped far past `requested_wait` (indicating system sleep/hibernation).
pub fn is_wake_jump(wall_elapsed_secs: i64, requested_wait: Duration) -> bool {
    let waited = i64::try_from(requested_wait.as_secs()).unwrap_or(i64::MAX);
    wall_elapsed_secs > waited.saturating_add(60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hourly_interval_checks_overdue_and_never_checked_sources() {
        let schedule = WatchedSchedule::Every { hours: 3 };
        let now = 1_700_000_000;
        let three_hours = 3 * 3600;

        assert!(is_source_overdue(schedule, None, now, 0));
        assert!(is_source_overdue(schedule, Some(now - three_hours), now, 0));
        assert!(!is_source_overdue(
            schedule,
            Some(now - three_hours + 1),
            now,
            0
        ));
        assert!(!is_source_overdue(WatchedSchedule::Off, None, now, 0));
    }

    #[test]
    fn daily_slot_handles_before_and_after_target_time() {
        let schedule = WatchedSchedule::Daily {
            hour: 9,
            minute: 30,
        };
        let now = 1_700_000_000;

        // Local clock is 08:00 -> last slot was yesterday at 09:30, next is today at 09:30 (in 90 min).
        let morning_secs = 8 * 3600;
        let last_before = last_daily_slot(now, morning_secs, 9, 30);
        let next_before = next_daily_slot(now, morning_secs, 9, 30);
        assert_eq!(next_before - now, 90 * 60);
        assert_eq!(next_before - last_before, DAY_SECS);
        // Checked yesterday evening (after yesterday's 09:30) -> not due yet at 08:00.
        assert!(!is_source_overdue(
            schedule,
            Some(last_before + 3600),
            now,
            morning_secs
        ));
        // Checked yesterday morning (before yesterday's 09:30) -> overdue!
        assert!(is_source_overdue(
            schedule,
            Some(last_before - 1),
            now,
            morning_secs
        ));

        // Local clock is 10:00 -> last slot was today at 09:30 (30 min ago), next is tomorrow at 09:30.
        let later_secs = 10 * 3600;
        let last_after = last_daily_slot(now, later_secs, 9, 30);
        assert_eq!(now - last_after, 30 * 60);
        assert!(is_source_overdue(
            schedule,
            Some(last_after - 1),
            now,
            later_secs
        ));
        assert!(!is_source_overdue(
            schedule,
            Some(last_after),
            now,
            later_secs
        ));
    }

    #[test]
    fn computes_next_check_at_and_detects_wake_jumps() {
        let now = 1_700_000_000;
        let schedule = WatchedSchedule::Every { hours: 6 };
        assert_eq!(next_check_at(schedule, [], now, 0), None);
        assert_eq!(
            next_check_at(schedule, [Some(now - 3600), Some(now - 600)], now, 0),
            Some(now + 5 * 3600)
        );
        assert_eq!(
            next_check_at(schedule, [Some(now - 3600), None], now, 0),
            Some(now)
        );

        let daily = WatchedSchedule::Daily {
            hour: 21,
            minute: 0,
        };
        let local = 20 * 3600; // 20:00, next is 21:00 (+3600s)
        let yesterday_slot = last_daily_slot(now, local, 21, 0);
        assert_eq!(
            next_check_at(daily, [Some(yesterday_slot + 10)], now, local),
            Some(now + 3600)
        );

        assert!(!is_wake_jump(31, Duration::from_secs(30)));
        assert!(is_wake_jump(600, Duration::from_secs(30)));
    }
}
