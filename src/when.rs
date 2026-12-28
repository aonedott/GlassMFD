//! Days and times the way this PC writes them.
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Year, month, day, weekday from Sunday, hour, minute and second here, for seconds since 1970.
#[cfg(windows)]
pub fn here(at: i64) -> [u16; 7] {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let t = (at + 11_644_473_600).max(0) as u64 * 10_000_000;
    let (mut utc, mut s) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 }, &mut utc);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut s);
    }
    [s.wYear, s.wMonth, s.wDay, s.wDayOfWeek, s.wHour, s.wMinute, s.wSecond]
}
#[cfg(not(windows))]
pub fn here(at: i64) -> [u16; 7] {
    let (days, rest) = (at.div_euclid(86400), at.rem_euclid(86400));
    // The usual way from days to a date, counting years from March.
    let z = days + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    [yoe + era * 400 + (month < 3) as i64, month, doy - (153 * mp + 2) / 5 + 1, (days + 4).rem_euclid(7), rest / 3600, rest / 60 % 60, rest % 60].map(|v| v as u16)
}

/// Does this PC count hours to twelve?
fn halves() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_ITIME};
        let mut b = [0u16; 4];
        let n = unsafe { GetLocaleInfoEx(None, LOCALE_ITIME, Some(&mut b)) };
        n > 0 && b[0] == b'0' as u16
    }
    #[cfg(not(windows))]
    false
}

pub fn time(at: i64, seconds: bool) -> String {
    let [.., h, m, s] = here(at);
    let end = if seconds { format!(":{s:02}") } else { String::new() };
    if halves() { format!("{:02}:{m:02}{end} {}", (h + 11) % 12 + 1, if h < 12 { "AM" } else { "PM" }) } else { format!("{h:02}:{m:02}{end}") }
}

const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
pub const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

pub fn day(at: i64) -> String {
    let [_, m, d, w, ..] = here(at);
    format!("{}, {d} {}", DAYS[w as usize % 7], MONTHS[(m as usize + 11) % 12])
}

/// Midnight here, this many days before the day of `at`.
pub fn midnight(at: i64, back: i64) -> i64 {
    let [.., h, m, s] = here(at);
    let t = at - h as i64 * 3600 - m as i64 * 60 - s as i64 - back * 86400;
    // Some days have 23 or 25 hours.
    match here(t)[4] as i64 { 0 => t, h if h >= 12 => t + (24 - h) * 3600, h => t - h * 3600 }
}
/// The start of the month this many before the one of `at`.
pub fn month(at: i64, back: i64) -> i64 {
    let mut t = midnight(at, here(at)[2] as i64 - 1);
    for _ in 0..back {
        let last = midnight(t, 1);
        t = midnight(last, here(last)[2] as i64 - 1);
    }
    t
}
