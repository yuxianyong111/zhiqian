//! Local-time and snapshot-naming helpers shared by storage and UI.

use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalDateTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub millis: u32,
}

#[cfg(windows)]
pub fn local_now() -> LocalDateTime {
    #[repr(C)]
    struct WinSystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(lp_system_time: *mut WinSystemTime);
    }

    let mut st = WinSystemTime {
        year: 0,
        month: 0,
        day_of_week: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        milliseconds: 0,
    };
    // SAFETY: WinSystemTime is a plain-old-data struct matching the Win32 layout,
    // and GetLocalTime only writes into the pointer we provide.
    unsafe { GetLocalTime(&mut st) };
    LocalDateTime {
        year: st.year as i32,
        month: st.month as u32,
        day: st.day as u32,
        hour: st.hour as u32,
        minute: st.minute as u32,
        second: st.second as u32,
        millis: st.milliseconds as u32,
    }
}

#[cfg(not(windows))]
pub fn local_now() -> LocalDateTime {
    from_unix_ms(now_ms())
}

/// Convert UTC milliseconds to a civil date/time. Used on non-Windows platforms
/// and as the deterministic core for unit tests.
#[cfg_attr(windows, allow(dead_code))]
pub fn from_unix_ms(ms: u64) -> LocalDateTime {
    let total_secs = ms / 1000;
    let days = (total_secs / 86_400) as i64;
    let secs_of_day = total_secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    LocalDateTime {
        year,
        month,
        day,
        hour: (secs_of_day / 3_600) as u32,
        minute: ((secs_of_day % 3_600) / 60) as u32,
        second: (secs_of_day % 60) as u32,
        millis: (ms % 1000) as u32,
    }
}

#[cfg_attr(windows, allow(dead_code))]
fn civil_from_days(days_since_epoch: i64) -> (i32, u32, u32) {
    // Howard Hinnant's civil_from_days algorithm (proleptic Gregorian calendar).
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = if m <= 2 { y + 1 } else { y } as i32;
    (year, m, d)
}

pub fn local_date_string() -> String {
    let now = local_now();
    format!("{:04}-{:02}-{:02}", now.year, now.month, now.day)
}

/// Validate and format a Gregorian calendar date as `YYYY-MM-DD`.
pub fn date_key(year: i32, month: u32, day: u32) -> Option<String> {
    if !(1..=9999).contains(&year) {
        return None;
    }
    let days = days_from_civil(year as i64, month, day);
    (civil_from_days(days) == (year, month, day)).then(|| format!("{year:04}-{month:02}-{day:02}"))
}

/// Parse a strict `YYYY-MM-DD` key. Invalid calendar dates (for example
/// `2026-02-30`) are rejected instead of silently rolling into the next month.
pub fn parse_date_key(key: &str) -> Option<(i32, u32, u32)> {
    let bytes = key.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes[..4].iter().all(u8::is_ascii_digit)
        || !bytes[5..7].iter().all(u8::is_ascii_digit)
        || !bytes[8..].iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    let year = key[..4].parse::<i32>().ok()?;
    let month = key[5..7].parse::<u32>().ok()?;
    let day = key[8..].parse::<u32>().ok()?;
    if !(1..=9999).contains(&year) {
        return None;
    }
    let (y, m, d) = civil_from_days(days_from_civil(year as i64, month, day));
    ((y, m, d) == (year, month, day)).then_some((year, month, day))
}

/// Shift a date key by whole days, used by the workbench's previous/next-day
/// browsing. Returns `None` for malformed input or dates outside 0001..=9999.
pub fn add_days_to_key(key: &str, delta: i64) -> Option<String> {
    let (year, month, day) = parse_date_key(key)?;
    let days = days_from_civil(year as i64, month, day).checked_add(delta)?;
    let (y, m, d) = civil_from_days(days);
    date_key(y, m, d)
}

/// "2026年12月28日" for the workbench heading.
pub fn pretty_date(key: &str) -> Option<String> {
    let (year, month, day) = parse_date_key(key)?;
    Some(format!("{year}年{month}月{day}日"))
}

/// Chinese weekday name for a validated date key.
pub fn weekday_cn(key: &str) -> Option<&'static str> {
    let (year, month, day) = parse_date_key(key)?;
    let days = days_from_civil(year as i64, month, day);
    let index = (days + 4).rem_euclid(7) as usize; // 1970-01-01 was a Thursday.
    ["周日", "周一", "周二", "周三", "周四", "周五", "周六"].get(index).copied()
}

/// Sortable timestamp prefix used in snapshot and trash names:
/// `YYYYMMDD-HHMMSS-mmm`.
pub fn stamp_now() -> String {
    let now = local_now();
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}-{:03}",
        now.year, now.month, now.day, now.hour, now.minute, now.second, now.millis
    )
}

/// Format a snapshot/trash name prefix for display. Returns `None` when the
/// prefix is not one of ours.
pub fn display_stamp(prefix: &str) -> Option<String> {
    let mut parts = prefix.split('-');
    let date = parts.next()?;
    let time = parts.next()?;
    let _millis = parts.next()?;
    if date.len() != 8 || time.len() != 6 {
        return None;
    }
    if !date.bytes().all(|b| b.is_ascii_digit()) || !time.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(format!(
        "{}-{}-{} {}:{}:{}",
        &date[0..4],
        &date[4..6],
        &date[6..8],
        &time[0..2],
        &time[2..4],
        &time[4..6]
    ))
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    // Inverse of `civil_from_days` (Howard Hinnant).
    let y = if month <= 2 { year - 1 } else { year } as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = month as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

/// Current local timezone offset in milliseconds, rounded to the minute.
fn local_offset_ms() -> i64 {
    let now = now_ms();
    let l = local_now();
    let local_pseudo_utc = days_from_civil(l.year as i64, l.month, l.day) * 86_400_000
        + (l.hour as i64) * 3_600_000
        + (l.minute as i64) * 60_000
        + (l.second as i64) * 1_000
        + l.millis as i64;
    let raw = local_pseudo_utc - now as i64;
    ((raw + 30_000).div_euclid(60_000)) * 60_000
}

fn local_from_unix_ms(ms: u64, offset_ms: i64) -> LocalDateTime {
    let shifted = (ms as i64 + offset_ms).max(0) as u64;
    from_unix_ms(shifted)
}

/// "MM-DD" in local time (for the sidebar date stamp).
pub fn month_day_at(ts_ms: u64, offset_ms: i64) -> String {
    let d = local_from_unix_ms(ts_ms, offset_ms);
    format!("{:02}-{:02}", d.month, d.day)
}

pub fn month_day(ts_ms: u64) -> String {
    month_day_at(ts_ms, local_offset_ms())
}

/// "YYYY-MM-DD HH:MM" in local time (tooltips, trash and history labels).
pub fn datetime_at(ts_ms: u64, offset_ms: i64) -> String {
    let d = local_from_unix_ms(ts_ms, offset_ms);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        d.year, d.month, d.day, d.hour, d.minute
    )
}

pub fn format_datetime(ts_ms: u64) -> String {
    datetime_at(ts_ms, local_offset_ms())
}

/// Short relative time. Kept for callers that still want it; the sidebar now
/// shows the month/day instead so notes can be located by the day they were written.
#[allow(dead_code)]
pub fn human_time(ts: u64) -> String {
    let diff = now_ms().saturating_sub(ts);
    if diff < 60_000 {
        "刚刚".into()
    } else if diff < 3_600_000 {
        format!("{} 分钟前", diff / 60_000)
    } else if diff < 86_400_000 {
        format!("{} 小时前", diff / 3_600_000)
    } else {
        format!("{} 天前", diff / 86_400_000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_conversion_matches_known_dates() {
        assert_eq!(
            from_unix_ms(0),
            LocalDateTime { year: 1970, month: 1, day: 1, hour: 0, minute: 0, second: 0, millis: 0 }
        );
        let leap = from_unix_ms(951_782_400_123);
        assert_eq!((leap.year, leap.month, leap.day), (2000, 2, 29));
        assert_eq!((leap.hour, leap.minute, leap.second, leap.millis), (0, 0, 0, 123));
        let end = from_unix_ms(86_399_999);
        assert_eq!((end.year, end.month, end.day), (1970, 1, 1));
        assert_eq!((end.hour, end.minute, end.second, end.millis), (23, 59, 59, 999));
        let next = from_unix_ms(86_400_000);
        assert_eq!((next.year, next.month, next.day), (1970, 1, 2));
    }

    #[test]
    fn stamp_round_trips_for_display() {
        assert_eq!(display_stamp("20261225-091230-123"), Some("2026-12-25 09:12:30".into()));
        assert_eq!(display_stamp("20261225-091230-123-0004"), Some("2026-12-25 09:12:30".into()));
        assert_eq!(display_stamp("not-a-stamp"), None);
        assert_eq!(display_stamp("2026122-091230-123"), None);
    }

    #[test]
    fn month_day_and_datetime_apply_timezone_offset() {
        // 2026-12-24 16:30:00 UTC is 2026-12-25 00:30 in UTC+8.
        let ts = days_from_civil(2026, 12, 24) as u64 * 86_400_000 + 16 * 3_600_000 + 30 * 60_000;
        assert_eq!(month_day_at(ts, 8 * 3_600_000), "12-25");
        assert_eq!(datetime_at(ts, 8 * 3_600_000), "2026-12-25 00:30");
        assert_eq!(month_day_at(ts, -5 * 3_600_000), "12-24");
        assert_eq!(datetime_at(ts, 0), "2026-12-24 16:30");
        // Pre-epoch guard: a huge negative offset never wraps around.
        assert_eq!(month_day_at(0, -86_400_000), "01-01");
    }

    #[test]
    fn local_month_day_matches_local_clock() {
        let now = local_now();
        assert_eq!(month_day(now_ms()), format!("{:02}-{:02}", now.month, now.day));
        let full = format_datetime(now_ms());
        assert_eq!(full, format!("{:04}-{:02}-{:02} {:02}:{:02}", now.year, now.month, now.day, now.hour, now.minute));
    }

    #[test]
    fn local_clock_returns_plausible_values() {
        let now = local_now();
        assert!((2000..=2200).contains(&now.year));
        assert!((1..=12).contains(&now.month));
        assert!((1..=31).contains(&now.day));
        assert!(now.hour < 24 && now.minute < 60 && now.second < 60);
    }

    #[test]
    fn date_keys_validate_leap_years_and_cross_month_boundaries() {
        assert_eq!(date_key(2026, 12, 28).as_deref(), Some("2026-12-28"));
        assert_eq!(parse_date_key("2024-02-29"), Some((2024, 2, 29)));
        assert_eq!(parse_date_key("2026-02-29"), None, "2026 is not a leap year");
        assert_eq!(parse_date_key("2026-02-30"), None);
        assert_eq!(parse_date_key("2026-13-01"), None);
        assert_eq!(parse_date_key("../../x"), None);
        assert_eq!(add_days_to_key("2026-12-31", 1).as_deref(), Some("2027-01-01"));
        assert_eq!(add_days_to_key("2024-03-01", -1).as_deref(), Some("2024-02-29"));
        assert_eq!(add_days_to_key("2026-12-28", -2).as_deref(), Some("2026-12-26"));
    }

    #[test]
    fn date_labels_use_chinese_and_weekdays_are_stable() {
        assert_eq!(pretty_date("2026-12-28").as_deref(), Some("2026年12月28日"));
        assert_eq!(weekday_cn("1970-01-01"), Some("周四"));
        assert_eq!(weekday_cn("2026-12-28"), Some("周一"));
        assert_eq!(pretty_date("bad"), None);
        assert_eq!(weekday_cn("2026-02-30"), None);
    }
}
