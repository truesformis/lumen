//! Local-timezone civil date helpers for structured date filters.
//!
//! Uses Windows timezone APIs (`TzSpecificLocalTimeToSystemTime` and
//! `SystemTimeToTzSpecificLocalTime`) so "today", "last week" and specific
//! dates follow the user's local timezone and daylight-saving rules.

use std::time::{SystemTime, UNIX_EPOCH};

/// Days since 1970-01-01 from a proleptic Gregorian civil date.
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = year - if month <= 2 { 1 } else { 0 };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let mp = if month > 2 { month as i64 - 3 } else { month as i64 + 9 };
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Civil date from days since 1970-01-01.
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + if m <= 2 { 1 } else { 0 }, m as u32, d as u32)
}

pub fn parse_iso_date(text: &str) -> Option<(i64, u32, u32)> {
    let mut parts = text.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1900..=2200).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    if day == 0 || day > 31 {
        return None;
    }
    let days = days_from_civil(year, month, day);
    let (cy, cm, cd) = civil_from_days(days);
    if (cy, cm, cd) != (year, month, day) {
        return None;
    }
    Some((year, month, day))
}

#[cfg(target_os = "windows")]
fn local_midnight_to_unix(year: i64, month: u32, day: u32) -> Option<i64> {
    use std::ptr;
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::Time::TzSpecificLocalTimeToSystemTime;

    let local = SYSTEMTIME {
        wYear: year as u16,
        wMonth: month as u16,
        wDayOfWeek: 0,
        wDay: day as u16,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    let mut utc = SYSTEMTIME {
        wYear: 0,
        wMonth: 0,
        wDayOfWeek: 0,
        wDay: 0,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    let ok = unsafe { TzSpecificLocalTimeToSystemTime(ptr::null(), &local, &mut utc) };
    if ok == 0 {
        return None;
    }
    Some(
        days_from_civil(utc.wYear as i64, utc.wMonth as u32, utc.wDay as u32) * 86_400
            + utc.wHour as i64 * 3600
            + utc.wMinute as i64 * 60
            + utc.wSecond as i64,
    )
}

#[cfg(target_os = "windows")]
fn unix_to_local_date(ts: i64) -> Option<(i64, u32, u32)> {
    use std::ptr;
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::Time::SystemTimeToTzSpecificLocalTime;

    let days = ts.div_euclid(86_400);
    let secs = ts.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let utc = SYSTEMTIME {
        wYear: year as u16,
        wMonth: month as u16,
        wDayOfWeek: 0,
        wDay: day as u16,
        wHour: (secs / 3600) as u16,
        wMinute: ((secs % 3600) / 60) as u16,
        wSecond: (secs % 60) as u16,
        wMilliseconds: 0,
    };
    let mut local = SYSTEMTIME {
        wYear: 0,
        wMonth: 0,
        wDayOfWeek: 0,
        wDay: 0,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    let ok = unsafe { SystemTimeToTzSpecificLocalTime(ptr::null(), &utc, &mut local) };
    if ok == 0 {
        return None;
    }
    Some((local.wYear as i64, local.wMonth as u32, local.wDay as u32))
}

#[cfg(not(target_os = "windows"))]
fn local_midnight_to_unix(year: i64, month: u32, day: u32) -> Option<i64> {
    Some(days_from_civil(year, month, day) * 86_400)
}

#[cfg(not(target_os = "windows"))]
fn unix_to_local_date(ts: i64) -> Option<(i64, u32, u32)> {
    Some(civil_from_days(ts.div_euclid(86_400)))
}

/// Unix timestamp of local midnight at the start of a civil date.
pub fn local_day_start(year: i64, month: u32, day: u32) -> i64 {
    local_midnight_to_unix(year, month, day)
        .unwrap_or_else(|| days_from_civil(year, month, day) * 86_400)
}

fn add_days(year: i64, month: u32, day: u32, delta: i64) -> (i64, u32, u32) {
    civil_from_days(days_from_civil(year, month, day) + delta)
}

/// Local civil date `(year, month, day)` for a Unix timestamp.
pub fn local_date(ts: i64) -> (i64, u32, u32) {
    unix_to_local_date(ts).unwrap_or_else(|| civil_from_days(ts.div_euclid(86_400)))
}

pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn day_bounds_for(y: i64, m: u32, d: u32) -> (i64, i64) {
    let start = local_day_start(y, m, d);
    let (ny, nm, nd) = add_days(y, m, d, 1);
    (start, local_day_start(ny, nm, nd))
}

/// Inclusive day boundaries as `[start, end)` in local time.
pub fn day_bounds(now: i64) -> (i64, i64) {
    let (y, m, d) = local_date(now);
    day_bounds_for(y, m, d)
}

pub fn yesterday_bounds(now: i64) -> (i64, i64) {
    let (y, m, d) = local_date(now);
    let (py, pm, pd) = add_days(y, m, d, -1);
    day_bounds_for(py, pm, pd)
}

/// Date boundaries for one specific local civil date.
pub fn date_bounds(year: i64, month: u32, day: u32) -> (i64, i64) {
    day_bounds_for(year, month, day)
}

/// Last `n` days including today, as `[start, tomorrow midnight)`.
pub fn last_days_bounds(now: i64, n: i64) -> (i64, i64) {
    let n = n.clamp(1, 3660);
    let (y, m, d) = local_date(now);
    let (sy, sm, sd) = add_days(y, m, d, -(n - 1));
    let (_, end) = day_bounds_for(y, m, d);
    (local_day_start(sy, sm, sd), end)
}

/// Monday-based local week containing `now`.
pub fn this_week_bounds(now: i64) -> (i64, i64) {
    let (y, m, d) = local_date(now);
    let days = days_from_civil(y, m, d);
    // 1970-01-01 was Thursday; Monday = 0.
    let weekday = (days + 3).rem_euclid(7);
    let (sy, sm, sd) = add_days(y, m, d, -weekday);
    let (ey, em, ed) = add_days(sy, sm, sd, 7);
    (local_day_start(sy, sm, sd), local_day_start(ey, em, ed))
}

pub fn last_week_bounds(now: i64) -> (i64, i64) {
    let (start, _) = this_week_bounds(now);
    let (y, m, d) = local_date(start + 3600);
    let (py, pm, pd) = add_days(y, m, d, -7);
    (local_day_start(py, pm, pd), local_day_start(y, m, d))
}

pub fn this_month_bounds(now: i64) -> (i64, i64) {
    let (y, m, _) = local_date(now);
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    (local_day_start(y, m, 1), local_day_start(ny, nm, 1))
}

pub fn last_month_bounds(now: i64) -> (i64, i64) {
    let (y, m, _) = local_date(now);
    let (py, pm) = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
    let (ny, nm) = (y, m);
    (local_day_start(py, pm, 1), local_day_start(ny, nm, 1))
}

/// Previous `n` calendar months plus the current one, ending tomorrow.
pub fn last_months_bounds(now: i64, n: i64) -> (i64, i64) {
    let n = n.clamp(1, 120) as i32;
    let (y, m, _) = local_date(now);
    let mut total = y * 12 + (m as i64 - 1) - (n as i64 - 1);
    let sy = total.div_euclid(12);
    let sm = (total.rem_euclid(12) + 1) as u32;
    total = y * 12 + (m as i64 - 1) - (n as i64 - 1) + n as i64;
    let ey = total.div_euclid(12);
    let em = (total.rem_euclid(12) + 1) as u32;
    (local_day_start(sy, sm, 1), local_day_start(ey, em, 1))
}

pub fn year_bounds(year: i64) -> (i64, i64) {
    (local_day_start(year, 1, 1), local_day_start(year + 1, 1, 1))
}

/// Strictly before the given local date (exclusive midnight at its start).
pub fn before_date(year: i64, month: u32, day: u32) -> (Option<i64>, Option<i64>) {
    (None, Some(local_day_start(year, month, day)))
}

/// Strictly after the given local date (starts next local midnight).
pub fn after_date(year: i64, month: u32, day: u32) -> (Option<i64>, Option<i64>) {
    let (ny, nm, nd) = add_days(year, month, day, 1);
    (Some(local_day_start(ny, nm, nd)), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_conversions_roundtrip() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(
            civil_from_days(days_from_civil(2026, 3, 1)),
            (2026, 3, 1)
        );
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
        assert!(parse_iso_date("2026-02-29").is_none());
        assert_eq!(parse_iso_date("2026-03-01"), Some((2026, 3, 1)));
    }

    #[test]
    fn local_ranges_are_ordered_and_cover_days() {
        let now = now_secs();
        let (start, end) = day_bounds(now);
        assert!(start <= now && now < end);
        assert!(end - start >= 23 * 3600 && end - start <= 25 * 3600);
        let (ys, ye) = yesterday_bounds(now);
        assert!(ys < start && ye == start);
        let (ls, le) = last_days_bounds(now, 7);
        assert!(ls >= start - 7 * 86_400 && le == end);
        let (ws, we) = this_week_bounds(now);
        assert!(ws <= start && we > start);
        let (pws, pwe) = last_week_bounds(now);
        assert!(pws < ws && pwe == ws);
        let (ms, me) = this_month_bounds(now);
        assert!(ms <= now && me > now);
        let (pms, pme) = last_month_bounds(now);
        assert!(pms < ms && pme == ms);
        let (y_start, y_end) = year_bounds(2025);
        let (y2_start, _) = year_bounds(2026);
        assert!(y_start < y2_start && y2_start == y_end);
        let local = local_date(y_start + 3600);
        assert_eq!(local, (2025, 1, 1));
    }
}
