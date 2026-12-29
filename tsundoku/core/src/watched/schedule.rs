//! Scheduling math for automatic Watched source checks: startup/wake settle delay, unified `Off | Auto | Manual`
//! resolution with per-source overrides, adaptive cadence from recent post timestamps (with hiatus slowdown and
//! snap-back), overdue checks, and PC sleep/wake jump detection.

use std::time::Duration;

use serde::Serialize;
use ts_rs::TS;

use crate::local_time::Day;
use crate::settings::{
    AutoCapOverride, DEFAULT_AUTO_MAX_HOURS, DEFAULT_AUTO_MIN_HOURS, ManualCheckSchedule,
    SourceScheduleOverride, WatchedSchedule,
};

/// Delay after app launch or PC wake before running due scheduled checks.
pub const STARTUP_WAKE_SETTLE: Duration = Duration::from_secs(30);
/// Maximum sleep chunk so wall-clock wake jumps are noticed promptly.
pub(crate) const POLL_STEP: Duration = Duration::from_secs(30);
const DAY_SECS: i64 = 24 * 60 * 60;
const HOUR_SECS: i64 = 3600;
const MAX_SAMPLE_TIMESTAMPS: usize = 10;
const FALLBACK_AUTO_HOURS: f64 = 24.0;
const SAME_BATCH_SECS: i64 = 60;

/// Snapped adaptive check interval choices (hours): 1h, 3h, 6h, 12h, 24h, 2d, 3d, 7d, 14d, 30d.
pub const SNAP_INTERVAL_HOURS: &[u32] = &[1, 3, 6, 12, 24, 48, 72, 168, 336, 720];

/// Effective automatic check mode resolved for a single source.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum EffectiveScheduleMode {
    #[default]
    Off,
    Auto,
    Manual,
}

/// Core-computed check schedule summary exposed on `WatchedSource` for UI hints and tooltips.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WatchedSourceScheduleInfo {
    pub effective_mode: EffectiveScheduleMode,
    pub overridden: bool,
    #[ts(type = "number | null")]
    pub effective_interval_secs: Option<i64>,
    #[ts(type = "number | null")]
    pub next_check_at: Option<i64>,
    #[ts(type = "number | null")]
    pub median_post_gap_secs: Option<i64>,
    pub daily_hour: Option<u8>,
    pub daily_minute: Option<u8>,
}

/// When a source was last checked, and last woken up by hand.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CheckTimes {
    pub last_checked_at: Option<i64>,
    pub woken_at: Option<i64>,
}

/// Lightweight post-timing input extracted from `watched_items`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostTimestampSample {
    pub upload_date: Option<String>,
    pub approximate_date: Option<String>,
    pub first_seen_at: i64,
}

/// Whether a source found nothing new for so long that it's dormant: `after_days` between the last time it found something
/// (or was followed, or woken up) and its last check that worked, so failed checks never make one dormant.
pub fn is_dormant(after_days: Option<u32>, quiet_since: i64, last_worked_at: Option<i64>) -> bool {
    after_days
        .zip(last_worked_at)
        .is_some_and(|(days, worked)| {
            worked.saturating_sub(quiet_since) >= i64::from(days) * DAY_SECS
        })
}

/// Unix timestamp (seconds) of the most recent occurrence of local `hour:minute` at or before `now_unix_secs`.
pub fn last_daily_slot(now_unix_secs: i64, local_secs_of_day: u32, hour: u8, minute: u8) -> i64 {
    let target = i64::from(hour.min(23)) * HOUR_SECS + i64::from(minute.min(59)) * 60;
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

/// Snaps `target_hours` to the closest step in `SNAP_INTERVAL_HOURS` (ties favor the smaller/more frequent step).
pub fn nearest_snap_hours(target_hours: f64) -> u32 {
    let safe = target_hours.max(0.0);
    let mut best = SNAP_INTERVAL_HOURS[0];
    let mut best_diff = (f64::from(best) - safe).abs();
    for &step in &SNAP_INTERVAL_HOURS[1..] {
        let diff = (f64::from(step) - safe).abs();
        if diff < best_diff {
            best = step;
            best_diff = diff;
        }
    }
    best
}

/// Resolves a source's effective `WatchedSchedule` from global settings and its optional per-source override.
pub fn resolve_source_schedule(
    global: WatchedSchedule,
    override_opt: Option<SourceScheduleOverride>,
) -> WatchedSchedule {
    let global = global.checked();
    match override_opt.map(SourceScheduleOverride::checked) {
        None => global,
        Some(SourceScheduleOverride::Off) => WatchedSchedule::Off,
        Some(SourceScheduleOverride::Manual { schedule }) => WatchedSchedule::Manual {
            schedule: schedule.checked(),
        },
        Some(SourceScheduleOverride::Auto { cap }) => {
            let min_hours = match global {
                WatchedSchedule::Auto { min_hours, .. } => min_hours,
                _ => DEFAULT_AUTO_MIN_HOURS,
            };
            let max_hours = match cap {
                AutoCapOverride::Global => match global {
                    WatchedSchedule::Auto { max_hours, .. } => max_hours,
                    _ => Some(DEFAULT_AUTO_MAX_HOURS),
                },
                AutoCapOverride::Hours { hours } => Some(hours),
                AutoCapOverride::NoCap => None,
            };
            WatchedSchedule::Auto {
                min_hours,
                max_hours,
            }
            .checked()
        }
    }
}

/// Extracts up to `MAX_SAMPLE_TIMESTAMPS` newest post timestamps (seconds since 1970).
/// Prefers `upload_date` / `approximate_date` (YYYY-MM-DD at noon); falls back to distinct `first_seen_at`
/// discovery timestamps when fewer than two dated posts exist, collapsing same-batch initial follow imports.
pub fn collect_recent_post_timestamps(samples: &[PostTimestampSample]) -> Vec<i64> {
    let mut dated: Vec<i64> = samples
        .iter()
        .filter_map(|sample| {
            sample
                .upload_date
                .as_deref()
                .or(sample.approximate_date.as_deref())
                .and_then(Day::parse)
                .map(|day| day.epoch_days() * DAY_SECS + DAY_SECS / 2)
        })
        .collect();
    if dated.len() >= 2 {
        dated.sort_unstable_by(|a, b| b.cmp(a));
        dated.truncate(MAX_SAMPLE_TIMESTAMPS);
        return dated;
    }

    let mut seen: Vec<i64> = samples.iter().map(|sample| sample.first_seen_at).collect();
    seen.sort_unstable_by(|a, b| b.cmp(a));
    let mut distinct = Vec::new();
    for ts in seen {
        if distinct
            .last()
            .is_none_or(|prev: &i64| prev.saturating_sub(ts) > SAME_BATCH_SECS)
        {
            distinct.push(ts);
            if distinct.len() >= MAX_SAMPLE_TIMESTAMPS {
                break;
            }
        }
    }
    distinct
}

/// Computes `(effective_interval_secs, median_post_gap_secs)` for an `Auto` source. A source woken up by hand counts its
/// silence from then, so it's checked as often as when it last posted.
pub fn compute_auto_interval_secs(
    samples: &[PostTimestampSample],
    min_hours: u32,
    max_hours: Option<u32>,
    now_unix_secs: i64,
    woken_at: Option<i64>,
) -> (i64, Option<i64>) {
    let timestamps = collect_recent_post_timestamps(samples);
    let (target_hours, median_gap) = if timestamps.len() >= 2 {
        let mut gaps: Vec<i64> = timestamps
            .windows(2)
            .map(|pair| pair[0].saturating_sub(pair[1]))
            .collect();
        gaps.sort_unstable();
        let mid = gaps.len() / 2;
        let median = if gaps.len() % 2 == 1 {
            gaps[mid]
        } else {
            (gaps[mid - 1] + gaps[mid]) / 2
        };
        let hiatus_gap = now_unix_secs
            .saturating_sub(woken_at.map_or(timestamps[0], |woken| woken.max(timestamps[0])));
        let effective_cadence = median.max(hiatus_gap);
        (
            (effective_cadence as f64) / 3.0 / (HOUR_SECS as f64),
            Some(median),
        )
    } else {
        (FALLBACK_AUTO_HOURS, None)
    };

    let snapped = nearest_snap_hours(target_hours);
    let min_clamped = min_hours.max(1);
    let clamped = match max_hours {
        Some(cap) => snapped.clamp(min_clamped, cap.max(min_clamped)),
        None => snapped.max(min_clamped),
    };
    (i64::from(clamped) * HOUR_SECS, median_gap)
}

/// Evaluates a single source's effective schedule, cadence metadata, and next due timestamp, which an `unscheduled`
/// source (disabled or dormant) has none of.
pub fn evaluate_source_schedule(
    global: WatchedSchedule,
    override_opt: Option<SourceScheduleOverride>,
    samples: &[PostTimestampSample],
    CheckTimes {
        last_checked_at,
        woken_at,
    }: CheckTimes,
    unscheduled: bool,
    now_unix_secs: i64,
    local_secs_of_day: u32,
) -> WatchedSourceScheduleInfo {
    let overridden = override_opt.is_some();
    let effective = resolve_source_schedule(global, override_opt);

    match effective {
        WatchedSchedule::Off => WatchedSourceScheduleInfo {
            effective_mode: EffectiveScheduleMode::Off,
            overridden,
            effective_interval_secs: None,
            next_check_at: None,
            median_post_gap_secs: None,
            daily_hour: None,
            daily_minute: None,
        },
        WatchedSchedule::Auto {
            min_hours,
            max_hours,
        } => {
            let (interval, median_gap) =
                compute_auto_interval_secs(samples, min_hours, max_hours, now_unix_secs, woken_at);
            let next_check_at = (!unscheduled).then(|| {
                last_checked_at.map_or(now_unix_secs, |checked| {
                    checked.saturating_add(interval).max(now_unix_secs)
                })
            });
            WatchedSourceScheduleInfo {
                effective_mode: EffectiveScheduleMode::Auto,
                overridden,
                effective_interval_secs: Some(interval),
                next_check_at,
                median_post_gap_secs: median_gap,
                daily_hour: None,
                daily_minute: None,
            }
        }
        WatchedSchedule::Manual {
            schedule: ManualCheckSchedule::Every { hours },
        } => {
            let interval = i64::from(hours) * HOUR_SECS;
            let next_check_at = (!unscheduled).then(|| {
                last_checked_at.map_or(now_unix_secs, |checked| {
                    checked.saturating_add(interval).max(now_unix_secs)
                })
            });
            WatchedSourceScheduleInfo {
                effective_mode: EffectiveScheduleMode::Manual,
                overridden,
                effective_interval_secs: Some(interval),
                next_check_at,
                median_post_gap_secs: None,
                daily_hour: None,
                daily_minute: None,
            }
        }
        WatchedSchedule::Manual {
            schedule: ManualCheckSchedule::Daily { hour, minute },
        } => {
            let slot = last_daily_slot(now_unix_secs, local_secs_of_day, hour, minute);
            let overdue = last_checked_at.is_none_or(|checked| checked < slot);
            let next_check_at = (!unscheduled).then_some(if overdue {
                now_unix_secs
            } else {
                slot + DAY_SECS
            });
            WatchedSourceScheduleInfo {
                effective_mode: EffectiveScheduleMode::Manual,
                overridden,
                effective_interval_secs: Some(DAY_SECS),
                next_check_at,
                median_post_gap_secs: None,
                daily_hour: Some(hour),
                daily_minute: Some(minute),
            }
        }
    }
}

/// Whether a source is due under `effective` (with `samples` required only for `Auto`).
pub fn is_source_overdue_with_samples(
    effective: WatchedSchedule,
    samples: &[PostTimestampSample],
    last_checked_at: Option<i64>,
    now_unix_secs: i64,
    local_secs_of_day: u32,
    woken_at: Option<i64>,
) -> bool {
    match effective.checked() {
        WatchedSchedule::Off => false,
        WatchedSchedule::Auto {
            min_hours,
            max_hours,
        } => {
            let (interval, _) =
                compute_auto_interval_secs(samples, min_hours, max_hours, now_unix_secs, woken_at);
            last_checked_at.is_none_or(|checked| checked.saturating_add(interval) <= now_unix_secs)
        }
        WatchedSchedule::Manual {
            schedule: ManualCheckSchedule::Every { hours },
        } => {
            let interval = i64::from(hours) * HOUR_SECS;
            last_checked_at.is_none_or(|checked| checked.saturating_add(interval) <= now_unix_secs)
        }
        WatchedSchedule::Manual {
            schedule: ManualCheckSchedule::Daily { hour, minute },
        } => {
            let slot = last_daily_slot(now_unix_secs, local_secs_of_day, hour, minute);
            last_checked_at.is_none_or(|checked| checked < slot)
        }
    }
}

/// Whether a source with `last_checked_at` (seconds since 1970) is due under a fixed `schedule`.
pub fn is_source_overdue(
    schedule: WatchedSchedule,
    last_checked_at: Option<i64>,
    now_unix_secs: i64,
    local_secs_of_day: u32,
) -> bool {
    is_source_overdue_with_samples(
        schedule,
        &[],
        last_checked_at,
        now_unix_secs,
        local_secs_of_day,
        None,
    )
}

/// Returns `true` when wall-clock time jumped far past `requested_wait` (indicating system sleep/hibernation).
pub fn is_wake_jump(wall_elapsed_secs: i64, requested_wait: Duration) -> bool {
    let waited = i64::try_from(requested_wait.as_secs()).unwrap_or(i64::MAX);
    wall_elapsed_secs > waited.saturating_add(60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dated_samples(dates: &[&str]) -> Vec<PostTimestampSample> {
        dates
            .iter()
            .map(|date| PostTimestampSample {
                upload_date: Some((*date).to_owned()),
                approximate_date: None,
                first_seen_at: 1_700_000_000,
            })
            .collect()
    }

    fn day_noon(date: &str) -> i64 {
        Day::parse(date).unwrap().epoch_days() * DAY_SECS + DAY_SECS / 2
    }

    #[test]
    fn hourly_and_daily_intervals_check_overdue_and_never_checked_sources() {
        let hourly = WatchedSchedule::Manual {
            schedule: ManualCheckSchedule::Every { hours: 3 },
        };
        let now = 1_700_000_000;
        let three_hours = 3 * HOUR_SECS;

        assert!(is_source_overdue(hourly, None, now, 0));
        assert!(is_source_overdue(hourly, Some(now - three_hours), now, 0));
        assert!(!is_source_overdue(
            hourly,
            Some(now - three_hours + 1),
            now,
            0
        ));
        assert!(!is_source_overdue(WatchedSchedule::Off, None, now, 0));

        let daily = WatchedSchedule::Manual {
            schedule: ManualCheckSchedule::Daily {
                hour: 9,
                minute: 30,
            },
        };
        let morning_secs = 8 * 3600;
        let last_before = last_daily_slot(now, morning_secs, 9, 30);
        let next_before = next_daily_slot(now, morning_secs, 9, 30);
        assert_eq!(next_before - now, 90 * 60);
        assert!(!is_source_overdue(
            daily,
            Some(last_before + 3600),
            now,
            morning_secs
        ));
        assert!(is_source_overdue(
            daily,
            Some(last_before - 1),
            now,
            morning_secs
        ));
    }

    #[test]
    fn auto_cadence_computes_median_gaps_and_snaps_cleanly() {
        // Biweekly poster (14d median / 3 = 4.67d -> nearest step 3d = 72h).
        let biweekly = dated_samples(&["2026-12-15", "2026-12-01", "2026-11-17", "2026-11-03"]);
        let (interval, median) =
            compute_auto_interval_secs(&biweekly, 1, Some(720), day_noon("2026-12-16"), None);
        assert_eq!(median, Some(14 * DAY_SECS));
        assert_eq!(interval, 72 * HOUR_SECS);

        // Monthly poster (30d median / 3 = 10d -> nearest step 7d = 168h).
        let monthly = dated_samples(&["2026-12-01", "2026-11-01", "2026-10-02", "2026-09-02"]);
        let (interval, median) =
            compute_auto_interval_secs(&monthly, 1, Some(720), day_noon("2026-12-05"), None);
        assert_eq!(median, Some(30 * DAY_SECS));
        assert_eq!(interval, 168 * HOUR_SECS);

        // Daily poster (1d / 3 = 8h -> nearest step 6h).
        let daily = dated_samples(&["2026-12-10", "2026-12-09", "2026-12-08", "2026-12-07"]);
        let (interval, _) =
            compute_auto_interval_secs(&daily, 1, Some(168), day_noon("2026-12-10"), None);
        assert_eq!(interval, 6 * HOUR_SECS);
    }

    #[test]
    fn auto_cadence_slows_during_hiatus_and_snaps_back_on_new_post() {
        // Weekly poster silent for 60 days: effective cadence = 60d -> /3 = 20d -> snaps to 14d (336h) without cap,
        // or clamped to 7d (168h) with a 7d cap.
        let silent = dated_samples(&["2026-10-01", "2026-09-24", "2026-09-17"]);
        let (uncapped, median) =
            compute_auto_interval_secs(&silent, 1, None, day_noon("2026-11-30"), None);
        assert_eq!(median, Some(7 * DAY_SECS));
        assert_eq!(uncapped, 336 * HOUR_SECS);

        let (capped, _) =
            compute_auto_interval_secs(&silent, 1, Some(168), day_noon("2026-11-30"), None);
        assert_eq!(capped, 168 * HOUR_SECS);

        // New post arrives today -> hiatus drops to 0, snaps right back to 7d/3 = 56h -> 48h!
        let active = dated_samples(&["2026-11-30", "2026-11-23", "2026-11-16", "2026-11-09"]);
        let (snapped_back, _) =
            compute_auto_interval_secs(&active, 1, Some(168), day_noon("2026-11-30"), None);
        assert_eq!(snapped_back, 48 * HOUR_SECS);
    }

    #[test]
    fn auto_cadence_starts_over_when_a_source_is_woken_up() {
        let silent = dated_samples(&["2026-04-15", "2026-04-08", "2026-04-01"]);
        let now = day_noon("2026-11-30");
        let interval = |woken_at| compute_auto_interval_secs(&silent, 1, None, now, woken_at).0;
        assert_eq!(interval(None), 720 * HOUR_SECS);
        assert_eq!(interval(Some(now)), 48 * HOUR_SECS);
        // Its silence counts again from then.
        assert_eq!(interval(Some(now - 60 * DAY_SECS)), 336 * HOUR_SECS);
    }

    #[test]
    fn a_source_is_dormant_once_its_silence_reaches_the_days_at_a_check_that_worked() {
        let now = 1_700_000_000;
        let days_ago = |days: i64| now - days * DAY_SECS;
        assert!(is_dormant(Some(180), days_ago(180), Some(now)));
        assert!(!is_dormant(Some(180), days_ago(179), Some(now)));
        assert!(!is_dormant(Some(180), days_ago(400), Some(days_ago(300))));
        assert!(!is_dormant(Some(180), days_ago(400), None));
        assert!(!is_dormant(None, days_ago(400), Some(now)));
    }

    #[test]
    fn auto_cadence_falls_back_cleanly_for_sparse_and_batch_imported_items() {
        let now = 1_700_000_000;
        // Fewer than 2 items -> 24h fallback clamped to [floor, cap].
        let one = dated_samples(&["2026-12-01"]);
        let (interval, median) = compute_auto_interval_secs(&one, 6, Some(168), now, None);
        assert_eq!(median, None);
        assert_eq!(interval, 24 * HOUR_SECS);

        let (capped_down, _) = compute_auto_interval_secs(&one, 1, Some(12), now, None);
        assert_eq!(capped_down, 12 * HOUR_SECS);

        // Bulk-followed undated batch (all same first_seen_at) collapses to 1 timestamp -> fallback 24h.
        let batch: Vec<PostTimestampSample> = (0..5)
            .map(|offset| PostTimestampSample {
                upload_date: None,
                approximate_date: None,
                first_seen_at: now - offset * 5,
            })
            .collect();
        let (interval, median) = compute_auto_interval_secs(&batch, 1, Some(168), now, None);
        assert_eq!(median, None);
        assert_eq!(interval, 24 * HOUR_SECS);

        // Distinct multi-day discovery timestamps work when upload dates are absent.
        let discovered: Vec<PostTimestampSample> = [0, 3, 6]
            .into_iter()
            .map(|days| PostTimestampSample {
                upload_date: None,
                approximate_date: None,
                first_seen_at: now - days * DAY_SECS,
            })
            .collect();
        let (interval, median) = compute_auto_interval_secs(&discovered, 1, Some(168), now, None);
        assert_eq!(median, Some(3 * DAY_SECS));
        assert_eq!(interval, 24 * HOUR_SECS);
    }

    fn checked_at(at: i64) -> CheckTimes {
        CheckTimes {
            last_checked_at: Some(at),
            woken_at: None,
        }
    }

    #[test]
    fn resolves_mixed_global_and_per_source_overrides() {
        let global_auto = WatchedSchedule::Auto {
            min_hours: 3,
            max_hours: Some(168),
        };
        let now = day_noon("2026-12-10");
        let monthly = dated_samples(&["2026-12-01", "2026-11-01", "2026-10-02"]);

        // Follow Global Auto
        let info = evaluate_source_schedule(
            global_auto,
            None,
            &monthly,
            checked_at(now - 3600),
            false,
            now,
            12 * 3600,
        );
        assert_eq!(info.effective_mode, EffectiveScheduleMode::Auto);
        assert!(!info.overridden);
        assert_eq!(info.effective_interval_secs, Some(168 * HOUR_SECS));

        // Override Auto with stricter 24h cap
        let stricter = evaluate_source_schedule(
            global_auto,
            Some(SourceScheduleOverride::Auto {
                cap: AutoCapOverride::Hours { hours: 24 },
            }),
            &monthly,
            checked_at(now - 3600),
            false,
            now,
            12 * 3600,
        );
        assert!(stricter.overridden);
        assert_eq!(stricter.effective_interval_secs, Some(24 * HOUR_SECS));

        // Global Off + per-source Manual override still schedules
        let manual = evaluate_source_schedule(
            WatchedSchedule::Off,
            Some(SourceScheduleOverride::Manual {
                schedule: ManualCheckSchedule::Every { hours: 48 },
            }),
            &[],
            checked_at(now - HOUR_SECS),
            false,
            now,
            12 * 3600,
        );
        assert_eq!(manual.effective_mode, EffectiveScheduleMode::Manual);
        assert!(manual.overridden);
        assert_eq!(manual.effective_interval_secs, Some(48 * HOUR_SECS));
        assert_eq!(manual.next_check_at, Some(now + 47 * HOUR_SECS));

        // Global Auto + per-source Off disables automatic checks
        let off = evaluate_source_schedule(
            global_auto,
            Some(SourceScheduleOverride::Off),
            &monthly,
            checked_at(now - 10 * DAY_SECS),
            false,
            now,
            12 * 3600,
        );
        assert_eq!(off.effective_mode, EffectiveScheduleMode::Off);
        assert!(off.overridden);
        assert_eq!(off.next_check_at, None);

        assert!(!is_wake_jump(31, Duration::from_secs(30)));
        assert!(is_wake_jump(600, Duration::from_secs(30)));
    }
}
