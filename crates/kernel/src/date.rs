//! Calendar dates for expressions: today on this machine's clock, and dates written as YYYY-MM-DD.
use std::cell::Cell;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const WEEKDAYS: [&str; 7] = ["Thursday", "Friday", "Saturday", "Sunday", "Monday", "Tuesday", "Wednesday"];

/// Days since 1970-01-01 for a year, month (1 to 12) and day.
pub fn days_of(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

/// Year, month and day for a count of days since 1970-01-01.
pub fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

pub fn iso(days: i64) -> String {
    let (y, m, d) = civil(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Reads the date at the start of a text such as "2026-12-07" or "2026-12-07T10:00:00Z".
pub fn parse(text: &str) -> Option<i64> {
    let t = text.trim();
    let mut parts = t.get(..10).unwrap_or(t).splitn(3, '-');
    let (y, m, d): (i64, i64, i64) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    ((1..=12).contains(&m) && (1..=31).contains(&d) && civil(days_of(y, m, d)) == (y, m, d)).then(|| days_of(y, m, d))
}

/// A date written for people. Styles: short "Dec 18", long "Dec 18, 2026", month "December 2026", weekday "Friday".
pub fn written(days: i64, style: &str) -> Option<String> {
    let (y, m, d) = civil(days);
    let month = MONTHS[(m - 1) as usize];
    Some(match style {
        "" | "short" => format!("{} {d}", &month[..3]),
        "long" => format!("{} {d}, {y}", &month[..3]),
        "month" => format!("{month} {y}"),
        "weekday" => WEEKDAYS[days.rem_euclid(7) as usize].to_string(),
        _ => return None,
    })
}

fn local_now() -> i64 {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    #[cfg(unix)]
    {
        // the date where the person is, not in Greenwich
        let (t, mut tm) = (secs as libc::time_t, unsafe { std::mem::zeroed::<libc::tm>() });
        if !unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
            return days_of(i64::from(tm.tm_year) + 1900, i64::from(tm.tm_mon) + 1, i64::from(tm.tm_mday));
        }
    }
    secs.div_euclid(86400)
}

/// Today as days since 1970-01-01, on this machine's clock and in its time zone. MEDIUM_TODAY=YYYY-MM-DD fixes
/// it, for tests and for showing a world as it was on a day.
pub fn today() -> i64 {
    thread_local!(static SEEN: Cell<Option<(Instant, i64)>> = const { Cell::new(None) });
    SEEN.with(|s| match s.get() {
        Some((at, day)) if at.elapsed().as_secs() < 5 => day,
        _ => {
            let day = std::env::var("MEDIUM_TODAY").ok().and_then(|t| parse(&t)).unwrap_or_else(local_now);
            s.set(Some((Instant::now(), day)));
            day
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates_round_trip_and_are_written_for_people() {
        for (text, days) in [("1970-01-01", 0), ("2000-02-29", 11016), ("2026-12-07", 20794)] {
            assert_eq!((parse(text), iso(days)), (Some(days), text.to_string()));
        }
        assert_eq!(parse("2026-02-30"), None);
        assert_eq!(parse("soon"), None);
        let d = parse("2026-12-18T09:00:00Z").unwrap();
        assert_eq!((written(d, "short").unwrap(), written(d, "long").unwrap(), written(d, "month").unwrap(), written(d, "weekday").unwrap()), ("Dec 18".into(), "Dec 18, 2026".into(), "December 2026".into(), "Friday".into()));
        assert!(today() > 20000);
    }
}
