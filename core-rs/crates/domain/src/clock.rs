//! The time now, and every form in which a date is written or read.
//!
//! Times go through the core as Unix seconds. All other files ask here, so
//! that one library and one set of forms stand behind every date. "Local" is
//! the server's time zone (`TZ`).

use std::time::{Duration, SystemTime};

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};

/// A day of the calendar.
pub type Day = Date;

/// How a date is written.
#[derive(Debug, Clone, Copy)]
pub struct Form(&'static str);

impl Form {
    /// `2026-12-25 10:07:56`
    pub const TIME: Self = Self("%Y-%m-%d %H:%M:%S");
    /// `2026-12-25 10:07:56.042`
    pub const TIME_MILLIS: Self = Self("%Y-%m-%d %H:%M:%S%.3f");
    /// `2026-12-25T10:07:56Z`, for UTC only.
    pub const RFC3339: Self = Self("%Y-%m-%dT%H:%M:%SZ");
    /// `2026-12-25`
    pub const DAY: Self = Self("%Y-%m-%d");
    /// `2026-12`
    pub const MONTH: Self = Self("%Y-%m");
    /// `10:07:56`
    pub const CLOCK: Self = Self("%H:%M:%S");
    /// `20261225100756`, for file names.
    pub const DIGITS: Self = Self("%Y%m%d%H%M%S");
    /// `20261225_100756`, for file names.
    pub const DAY_AND_DIGITS: Self = Self("%Y%m%d_%H%M%S");
    /// `20261225`, for file names.
    pub const DAY_DIGITS: Self = Self("%Y%m%d");
}

/// Unix seconds.
pub fn now() -> i64 {
    Timestamp::now().as_second()
}

pub fn now_millis() -> i64 {
    Timestamp::now().as_millisecond()
}

pub fn now_micros() -> i64 {
    Timestamp::now().as_microsecond()
}

/// A time in the server's time zone; empty when no calendar has it.
pub fn local(ts: i64, form: Form) -> String {
    written(Timestamp::from_second(ts).ok(), TimeZone::system(), form)
}

/// [`local`] for Unix milliseconds.
pub fn local_millis(ts: i64, form: Form) -> String {
    written(
        Timestamp::from_millisecond(ts).ok(),
        TimeZone::system(),
        form,
    )
}

/// A time in UTC; empty when no calendar has it.
pub fn utc(ts: i64, form: Form) -> String {
    written(Timestamp::from_second(ts).ok(), TimeZone::UTC, form)
}

fn written(at: Option<Timestamp>, zone: TimeZone, form: Form) -> String {
    at.and_then(|t| jiff::fmt::strtime::format(form.0, &t.to_zoned_datetime(zone)).ok())
        .unwrap_or_default()
}

/// Reads an RFC 3339 time with its offset, as Unix milliseconds.
pub fn read_rfc3339_millis(text: &str) -> Option<i64> {
    text.parse::<Timestamp>()
        .ok()
        .map(Timestamp::as_millisecond)
}

/// Reads `2026-12-25`.
pub fn read_day(text: &str) -> Option<Day> {
    Date::strptime(Form::DAY.0, text).ok()
}

/// The day it is on the server at that time.
pub fn local_day(ts: i64) -> Option<Day> {
    let at = Timestamp::from_second(ts).ok()?;
    Some(at.to_zoned_datetime(TimeZone::system()).date())
}

/// The same day of the month before, or that month's last day.
pub fn month_before(day: Day) -> Option<Day> {
    day.checked_sub(1.month()).ok()
}

/// When the server's day began.
pub fn local_midnight(ts: i64) -> Option<SystemTime> {
    let at = Timestamp::from_second(ts).ok()?;
    let start = at
        .to_zoned_datetime(TimeZone::system())
        .start_of_day()
        .ok()?;
    let seconds = u64::try_from(start.timestamp().as_second()).ok()?;
    Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
}

/// A date and time as a clock on the server shows it, in Unix milliseconds.
/// An hour that comes twice, when summer time ends, is the first one.
pub fn from_local(
    (year, month, day): (i16, i8, i8),
    (hour, minute, second): (i8, i8, i8),
) -> Option<i64> {
    from_zone(
        TimeZone::system(),
        (year, month, day),
        (hour, minute, second),
    )
}

fn from_zone(
    zone: TimeZone,
    (year, month, day): (i16, i8, i8),
    (hour, minute, second): (i8, i8, i8),
) -> Option<i64> {
    let time = jiff::civil::Time::new(hour, minute, second, 0).ok()?;
    let at = Date::new(year, month, day).ok()?.to_datetime(time);
    Some(
        at.to_zoned_datetime(zone)
            .ok()?
            .timestamp()
            .as_millisecond(),
    )
}

/// The same time `months` calendar months before, in UTC. A day the month
/// does not have is its last one: 31 March − 1 month is the end of February.
pub fn months_before(ts: i64, months: i32) -> Option<i64> {
    let at = Timestamp::from_second(ts).ok()?;
    let then = at
        .to_zoned_datetime(TimeZone::UTC)
        .checked_sub(months.months())
        .ok()?;
    Some(then.timestamp().as_second())
}

/// Every month from one time to another, both included, as `2026-12` in UTC.
pub fn months_between(from: i64, to: i64) -> Vec<String> {
    let first = |ts: i64| {
        let at = Timestamp::from_second(ts).ok()?;
        Some(at.to_zoned_datetime(TimeZone::UTC).date().first_of_month())
    };
    let (Some(from), Some(to)) = (first(from), first(to)) else {
        return Vec::new();
    };
    std::iter::successors(Some(from), |month| month.checked_add(1.month()).ok())
        .take_while(|month| *month <= to)
        .map(|month| month.strftime(Form::MONTH.0).to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 25 December 2026, 07:07:56 UTC.
    const AT: i64 = 1_798_182_476;

    fn zone(name: &str) -> TimeZone {
        TimeZone::get(name).expect("time zone")
    }

    #[test]
    fn every_form_is_written_as_documented() {
        for (form, text) in [
            (Form::TIME, "2026-12-25 07:07:56"),
            (Form::TIME_MILLIS, "2026-12-25 07:07:56.000"),
            (Form::RFC3339, "2026-12-25T07:07:56Z"),
            (Form::DAY, "2026-12-25"),
            (Form::MONTH, "2026-12"),
            (Form::CLOCK, "07:07:56"),
            (Form::DIGITS, "20261225070756"),
            (Form::DAY_AND_DIGITS, "20261225_070756"),
            (Form::DAY_DIGITS, "20261225"),
        ] {
            assert_eq!(utc(AT, form), text);
        }
        let millis = Timestamp::from_millisecond(AT * 1000 + 42).ok();
        assert_eq!(
            written(millis, TimeZone::UTC, Form::TIME_MILLIS),
            "2026-12-25 07:07:56.042"
        );
        assert_eq!(utc(0, Form::TIME), "1970-01-01 00:00:00");
        assert_eq!(utc(i64::MAX, Form::TIME), "");
    }

    #[test]
    fn local_times_follow_the_zone_and_its_summer_time() {
        let shown = |ts, name| written(Timestamp::from_second(ts).ok(), zone(name), Form::TIME);
        assert_eq!(shown(AT, "Asia/Baghdad"), "2026-12-25 10:07:56");
        assert_eq!(shown(AT, "Europe/Berlin"), "2026-12-25 08:07:56");
        // Half a year earlier Berlin has summer time.
        assert_eq!(
            shown(AT - 182 * 86_400, "Europe/Berlin"),
            "2026-06-26 09:07:56"
        );
    }

    #[test]
    fn a_local_time_is_read_in_its_zone() {
        let read = |date, time| from_zone(zone("Europe/Berlin"), date, time);
        assert_eq!(read((2026, 12, 25), (8, 7, 56)), Some(AT * 1000));
        // 02:30 comes twice on 25 October 2026; the first is at 00:30 UTC.
        assert_eq!(
            read((2026, 10, 25), (2, 30, 0)),
            read_rfc3339_millis("2026-10-25T00:30:00Z")
        );
        // 02:30 does not come on 29 March 2026: an hour later then.
        assert_eq!(
            read((2026, 3, 29), (2, 30, 0)),
            read_rfc3339_millis("2026-03-29T01:30:00Z")
        );
        assert_eq!(read((2026, 2, 30), (0, 0, 0)), None);
        assert_eq!(read((2026, 2, 1), (24, 0, 0)), None);
    }

    #[test]
    fn rfc3339_needs_its_offset() {
        assert_eq!(
            read_rfc3339_millis("2026-12-25T10:07:56.042+03:00"),
            Some(AT * 1000 + 42)
        );
        assert_eq!(read_rfc3339_millis("2026-12-25T10:07:56"), None);
        assert_eq!(read_rfc3339_millis("yesterday"), None);
    }

    #[test]
    fn days_and_months() {
        let day = |text| read_day(text).expect("day");
        assert!(day("2026-12-25") > day("2026-12-24"));
        assert_eq!(read_day("2026-02-30"), None);
        assert_eq!(read_day("2026-12-25.log"), None);
        assert_eq!(month_before(day("2026-03-31")), read_day("2026-02-28"));
        assert_eq!(
            months_before(AT, 12).map(|ts| utc(ts, Form::TIME)),
            Some("2025-12-25 07:07:56".to_owned())
        );
        assert_eq!(
            months_between(AT - 40 * 86_400, AT + 7 * 86_400),
            ["2026-11", "2026-12", "2027-01"]
        );
        assert!(months_between(AT, AT - 40 * 86_400).is_empty());
    }

    #[test]
    fn the_servers_day_began_before_now() {
        let midnight = local_midnight(AT).expect("midnight");
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(AT as u64);
        assert!(at.duration_since(midnight).expect("before") < Duration::from_secs(25 * 3600));
        assert!(local_day(AT).is_some());
    }
}
