//! The local clock, for times a tool gives as a time of day: gallery-dl says until when it waits for X's limit as
//! "01:12:17" (`gallery::waits_until`), and for the debug log's lines and its days (`debug_log`).

use std::fmt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DAY: u32 = 24 * 60 * 60;

/// A calendar day, counted from 1 January 1970, so days can be added and compared. Written as YYYY-MM-DD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Day(i64);

impl Day {
    /// The day of a date, or `None` when the month or the day can't be one.
    pub(crate) fn from_date(year: i64, month: u32, day: u32) -> Option<Self> {
        if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
            return None;
        }
        // Howard Hinnant's days_from_civil: the year starts in March, so February's length comes last.
        let year = if month <= 2 { year - 1 } else { year };
        let era = year.div_euclid(400);
        let year_of_era = year - era * 400;
        let month_from_march = i64::from((month + 9) % 12);
        let day_of_year = (153 * month_from_march + 2) / 5 + i64::from(day) - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        Some(Self(era * 146_097 + day_of_era - 719_468))
    }

    /// The date this day is: its year, month and day of the month.
    pub(crate) fn date(self) -> (i64, u32, u32) {
        // Howard Hinnant's civil_from_days.
        let days = self.0 + 719_468;
        let era = days.div_euclid(146_097);
        let day_of_era = days - era * 146_097;
        let year_of_era =
            (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month_from_march = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
        let month = if month_from_march < 10 {
            month_from_march + 3
        } else {
            month_from_march - 9
        };
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        // Both are small: a month is 1 to 12 and a day 1 to 31.
        (year, month as u32, day as u32)
    }

    /// Reads a day written as YYYY-MM-DD.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut parts = text.trim().splitn(3, '-');
        let year = parts.next()?.parse().ok()?;
        let month = parts.next()?.parse().ok()?;
        let day = parts.next()?.parse().ok()?;
        Self::from_date(year, month, day)
    }

    /// The day `days` after this one, or before it when `days` is negative.
    pub(crate) fn plus(self, days: i64) -> Self {
        Self(self.0 + days)
    }

    /// How many days after `earlier` this one is: negative when it's before.
    pub(crate) fn since(self, earlier: Self) -> i64 {
        self.0 - earlier.0
    }

    /// Days since 1970-01-01.
    pub(crate) fn epoch_days(self) -> i64 {
        self.0
    }
}

impl fmt::Display for Day {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month, day) = self.date();
        write!(formatter, "{year:04}-{month:02}-{day:02}")
    }
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// A moment as the local clock shows it: its day and its time of day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct LocalMoment {
    pub day: Day,
    /// Since midnight.
    pub milliseconds: u32,
}

impl LocalMoment {
    /// Parses `"YYYY-MM-DD HH:MM:SS.mmm"` from the start of a debug log line (followed by a space or end of line).
    pub(crate) fn parse_prefix(line: &str) -> Option<Self> {
        let bytes = line.as_bytes();
        if bytes.len() < 23 {
            return None;
        }
        if bytes[10] != b' ' || bytes[13] != b':' || bytes[16] != b':' || bytes[19] != b'.' {
            return None;
        }
        if bytes.len() > 23 && bytes[23] != b' ' {
            return None;
        }
        let day = Day::parse(line.get(0..10)?)?;
        let hour: u32 = line.get(11..13)?.parse().ok()?;
        let minute: u32 = line.get(14..16)?.parse().ok()?;
        let second: u32 = line.get(17..19)?.parse().ok()?;
        let millis: u32 = line.get(20..23)?.parse().ok()?;
        if hour > 23 || minute > 59 || second > 59 || millis > 999 {
            return None;
        }
        let milliseconds = ((hour * 60 + minute) * 60 + second) * 1000 + millis;
        Some(Self { day, milliseconds })
    }

    /// The moment `hours` earlier on the local clock, rolling across midnight, months, and years cleanly.
    pub(crate) fn minus_hours(self, hours: u32) -> Self {
        let day_ms = i64::from(DAY) * 1000;
        let total =
            self.day.0 * day_ms + i64::from(self.milliseconds) - i64::from(hours) * 3_600_000;
        Self {
            day: Day(total.div_euclid(day_ms)),
            milliseconds: total.rem_euclid(day_ms) as u32,
        }
    }
}

impl fmt::Display for LocalMoment {
    /// As "2026-12-06 14:03:22.123".
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let seconds = self.milliseconds / 1000;
        write!(
            formatter,
            "{} {:02}:{:02}:{:02}.{:03}",
            self.day,
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60,
            self.milliseconds % 1000
        )
    }
}

/// Now, as the local clock shows it.
#[cfg(windows)]
pub(crate) fn now() -> LocalMoment {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;

    // SAFETY: GetLocalTime only writes the SYSTEMTIME it's given, which lives through the call.
    let time = unsafe {
        let mut time: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut time);
        time
    };
    let day = Day::from_date(
        i64::from(time.wYear),
        u32::from(time.wMonth),
        u32::from(time.wDay),
    )
    .unwrap_or(Day(0));
    let milliseconds = ((u32::from(time.wHour) * 60 + u32::from(time.wMinute)) * 60
        + u32::from(time.wSecond))
        * 1000
        + u32::from(time.wMilliseconds);
    LocalMoment { day, milliseconds }
}

/// Tsundoku only runs on Windows; elsewhere, where only its tests build, the clock is read as UTC.
#[cfg(not(windows))]
pub(crate) fn now() -> LocalMoment {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let milliseconds = since.as_millis();
    let per_day = u128::from(DAY) * 1000;
    LocalMoment {
        day: Day((milliseconds / per_day) as i64),
        milliseconds: (milliseconds % per_day) as u32,
    }
}

/// When the local clock next shows `time_of_day` (seconds since midnight), in milliseconds since 1970. A time further
/// off than `at_most` isn't believed (a clock set back for winter between the two, or no local clock to read): it's
/// `at_most` from now instead.
pub(crate) fn next(time_of_day: u32, at_most: Duration) -> i64 {
    let ahead = seconds_of_day()
        .map(|now| seconds_ahead(now, time_of_day))
        .filter(|ahead| u64::from(*ahead) <= at_most.as_secs())
        .map_or(at_most, |ahead| Duration::from_secs(u64::from(ahead)));
    let then = SystemTime::now() + ahead;
    then.duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|since| i64::try_from(since.as_millis()).ok())
        .unwrap_or(i64::MAX)
}

/// How many seconds from `now` until the clock shows `then`, both in seconds since midnight: later today, or tomorrow
/// when `then` is past.
fn seconds_ahead(now: u32, then: u32) -> u32 {
    (then % DAY + DAY - now % DAY) % DAY
}

/// The local time of day, in seconds since midnight.
#[cfg(windows)]
fn seconds_of_day() -> Option<u32> {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;

    // SAFETY: GetLocalTime only writes the SYSTEMTIME it's given, which lives through the call.
    let time = unsafe {
        let mut time: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut time);
        time
    };
    Some(u32::from(time.wHour) * 3600 + u32::from(time.wMinute) * 60 + u32::from(time.wSecond))
}

/// Tsundoku only runs on Windows; elsewhere, where only its tests build, the local time isn't read.
#[cfg(not(windows))]
fn seconds_of_day() -> Option<u32> {
    None
}

/// Seconds since midnight on the local clock (or UTC where tests run off Windows).
pub(crate) fn local_seconds_of_day() -> u32 {
    seconds_of_day().unwrap_or_else(|| now().milliseconds / 1000)
}

/// Formats seconds since Unix epoch as UTC ISO 8601 (`YYYY-MM-DDTHH:MM:SSZ`) for CSV exports.
pub(crate) fn format_utc_iso8601(seconds: i64) -> String {
    let day = Day(seconds.div_euclid(i64::from(DAY)));
    let secs = seconds.rem_euclid(i64::from(DAY));
    let hours = secs / 3600;
    let minutes = (secs / 60) % 60;
    let remaining = secs % 60;
    format!("{day}T{hours:02}:{minutes:02}:{remaining:02}Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_the_seconds_until_a_time_of_day() {
        assert_eq!(seconds_ahead(3600, 3600 + 14 * 60), 14 * 60);
        assert_eq!(seconds_ahead(3600, 3600), 0);
        // Ten minutes to midnight, until five past.
        assert_eq!(seconds_ahead(DAY - 600, 300), 900);
    }

    #[test]
    fn counts_days_across_months_years_and_leap_days() {
        let day = Day::from_date(2026, 12, 6).unwrap();
        assert_eq!(day.to_string(), "2026-12-06");
        assert_eq!(day.plus(6).to_string(), "2026-12-12");
        assert_eq!(day.plus(26).to_string(), "2027-01-01");
        assert_eq!(Day::from_date(1970, 1, 1), Some(Day(0)));
        let leap = Day::from_date(2028, 2, 28).unwrap();
        assert_eq!(leap.plus(1).to_string(), "2028-02-29");
        assert_eq!(leap.plus(2).to_string(), "2028-03-01");
        assert_eq!(
            Day::from_date(2100, 2, 28).unwrap().plus(1).to_string(),
            "2100-03-01"
        );
        assert_eq!(Day::parse("2026-12-06"), Some(day));
        assert_eq!(day.plus(9).since(day), 9);
        for wrong in ["2026-02-30", "2026-13-01", "2026-12", "yesterday", ""] {
            assert_eq!(Day::parse(wrong), None, "{wrong}");
        }
        // Every day of four years reads back as itself.
        let start = Day::from_date(2024, 1, 1).unwrap();
        for offset in 0..1461 {
            let day = start.plus(offset);
            let (year, month, date) = day.date();
            assert_eq!(Day::from_date(year, month, date), Some(day));
        }
    }

    #[test]
    fn writes_a_moment_to_the_millisecond() {
        let moment = LocalMoment {
            day: Day::from_date(2026, 12, 6).unwrap(),
            milliseconds: ((14 * 60 + 3) * 60 + 22) * 1000 + 123,
        };
        assert_eq!(moment.to_string(), "2026-12-06 14:03:22.123");
    }

    #[test]
    fn parses_log_prefixes_and_subtracts_hours_across_boundaries() {
        let parsed =
            LocalMoment::parse_prefix("2026-12-06 14:03:22.123  Pending   started").unwrap();
        assert_eq!(parsed.to_string(), "2026-12-06 14:03:22.123");
        assert_eq!(
            LocalMoment::parse_prefix("2026-12-06 14:03:22.123"),
            Some(parsed)
        );
        assert!(parsed.minus_hours(1) < parsed);
        assert_eq!(parsed.minus_hours(1).to_string(), "2026-12-06 13:03:22.123");
        assert_eq!(
            parsed.minus_hours(24).to_string(),
            "2026-12-05 14:03:22.123"
        );
        let new_year = LocalMoment::parse_prefix("2027-01-01 00:30:00.500  App       hi").unwrap();
        assert_eq!(
            new_year.minus_hours(1).to_string(),
            "2026-12-31 23:30:00.500"
        );
        for invalid in [
            "                                   indented continuation",
            "2026-12-06 14:03:22.123x not a space",
            "2026-12-06 24:00:00.000  App       bad hour",
            "2026-02-30 10:00:00.000  App       bad day",
            "short",
        ] {
            assert_eq!(LocalMoment::parse_prefix(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn formats_utc_iso8601_timestamps() {
        assert_eq!(format_utc_iso8601(0), "1970-01-01T00:00:00Z");
        // 2026-12-18 14:35:09 UTC
        let stamp = (Day::from_date(2026, 12, 18).unwrap().0 * 86_400) + 14 * 3600 + 35 * 60 + 9;
        assert_eq!(format_utc_iso8601(stamp), "2026-12-18T14:35:09Z");
    }

    #[test]
    fn a_time_too_far_off_is_taken_as_the_longest_wait() {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as i64);
        let quarter = Duration::from_secs(15 * 60);
        // Whatever the clock shows, a time 12 hours off is more than a quarter of an hour away.
        let far = seconds_of_day().map_or(0, |now| (now + DAY / 2) % DAY);
        let until = next(far, quarter);
        assert!((until - now - 900_000).abs() < 5_000, "{}", until - now);
        if let Some(now_of_day) = seconds_of_day() {
            let soon = next((now_of_day + 120) % DAY, quarter);
            assert!((soon - now - 120_000).abs() < 5_000, "{}", soon - now);
        }
    }
}
