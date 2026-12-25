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

/// Short relative time for the sidebar. Future timestamps (clock skew) count as
/// "刚刚" instead of wrapping around.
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
    fn local_clock_returns_plausible_values() {
        let now = local_now();
        assert!((2000..=2200).contains(&now.year));
        assert!((1..=12).contains(&now.month));
        assert!((1..=31).contains(&now.day));
        assert!(now.hour < 24 && now.minute < 60 && now.second < 60);
    }
}
