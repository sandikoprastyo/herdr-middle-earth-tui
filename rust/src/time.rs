//! Just enough calendar work: local stamps, local midnight and reading ISO dates.
use std::time::{SystemTime, UNIX_EPOCH};

#[repr(C)]
#[derive(Default)]
struct SystemTimeFields {
    year: u16,
    month: u16,
    weekday: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    millis: u16,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLocalTime(out: *mut SystemTimeFields);
}

const DAY_MS: i64 = 86_400_000;
// As toLocaleDateString writes them in en-GB and id-ID.
const MONTHS: [[&str; 12]; 2] = [
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sept", "Oct", "Nov", "Dec"],
    ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"],
];

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn local() -> SystemTimeFields {
    let mut t = SystemTimeFields::default();
    unsafe { GetLocalTime(&mut t) };
    t
}

// Howard Hinnant's civil calendar conversions.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, doy - (153 * mp + 2) / 5 + 1)
}

/// The local hour, 0 to 23.
pub fn hour() -> u16 {
    local().hour
}

/// "29/12, 16:45" (Indonesian "16.45"), as the note headings are written.
pub fn stamp() -> String {
    let t = local();
    let colon = [':', '.'][crate::text::language()];
    format!("{:02}/{:02}, {:02}{colon}{:02}", t.day, t.month, t.hour, t.minute)
}

/// "29 Dec 2026", or "29 Des 2026"
pub fn today() -> String {
    let t = local();
    format!("{} {} {}", t.day, MONTHS[crate::text::language()][usize::from(t.month.clamp(1, 12)) - 1], t.year)
}

/// The UTC time as a file name: 2026-12-29T09-45-12-123Z.
pub fn file_stamp(ms: i64) -> String {
    let (year, month, day) = civil_from_days(ms.div_euclid(DAY_MS));
    let rest = ms.rem_euclid(DAY_MS);
    format!("{year}-{month:02}-{day:02}T{:02}-{:02}-{:02}-{:03}Z", rest / 3_600_000, rest / 60_000 % 60, rest / 1000 % 60, rest % 1000)
}

pub fn iso(ms: i64) -> String {
    let s = file_stamp(ms);
    format!("{}:{}:{}.{}", &s[..13], &s[14..16], &s[17..19], &s[20..])
}

/// Epoch milliseconds of today's local midnight.
pub fn midnight_ms() -> i64 {
    let t = local();
    let since = (i64::from(t.hour) * 3600 + i64::from(t.minute) * 60 + i64::from(t.second)) * 1000 + i64::from(t.millis);
    let start = now_ms() - since;
    // The two clocks are read a moment apart; midnight sits on a whole second.
    (start + 500).div_euclid(1000) * 1000
}

/// "2026-12-31" or "2026-12-01T10:00:00.000+0700" to epoch milliseconds.
pub fn parse_ms(text: &str) -> Option<i64> {
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let mut ms = days_from_civil(number(0, 4)?, number(5, 7)?, number(8, 10)?) * DAY_MS;
    if text.len() > 10 {
        ms += number(11, 13)? * 3_600_000 + number(14, 16)? * 60_000 + number(17, 19).unwrap_or(0) * 1000;
        let zone = text.get(19..).unwrap_or("");
        if let Some(at) = zone.find(['+', '-']) {
            let digits: String = zone[at + 1..].chars().filter(char::is_ascii_digit).collect();
            let hours: i64 = digits.get(..2)?.parse().ok()?;
            let minutes: i64 = digits.get(2..4).and_then(|m| m.parse().ok()).unwrap_or(0);
            let offset = (hours * 60 + minutes) * 60_000;
            ms -= if zone[at..].starts_with('+') { offset } else { -offset };
        }
    }
    Some(ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes_dates() {
        assert_eq!(parse_ms("2026-12-31"), Some(1_798_675_200_000));
        // Byte 19 falls inside the accented letter.
        assert!(parse_ms("2026-12-31T00:00:0\u{e9}+0700").is_some());
        assert_eq!(parse_ms("2026-12-31T07:00:00.000+0700"), parse_ms("2026-12-31"));
        assert_eq!(file_stamp(1_798_675_200_123), "2026-12-31T00-00-00-123Z");
        assert_eq!(iso(1_798_675_200_123), "2026-12-31T00:00:00.123Z");
    }
}
