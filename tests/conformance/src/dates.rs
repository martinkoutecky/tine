//! Just enough of the calendar: today, days between, and moving the dates in the query graph.

/// Days since 1970-01-01.
pub fn days(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Today in UTC; the programs under test run with `TZ=UTC`.
pub fn today() -> i64 {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    (s / 86400) as i64
}

pub fn parse_iso(s: &str) -> i64 {
    let mut it = s.split('-').map(|p| p.parse::<i64>().expect("yyyy-mm-dd"));
    let (y, m, d) = (it.next().unwrap(), it.next().unwrap(), it.next().unwrap());
    days(y, m as u32, d as u32)
}

pub fn iso(z: i64, sep: char) -> String {
    let (y, m, d) = civil(z);
    format!("{y:04}{sep}{m:02}{sep}{d:02}")
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const WEEKDAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];

pub fn ordinal(d: u32) -> String {
    let suffix = match (d % 10, d % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{d}{suffix}")
}

/// The title of a day under the usual format, `MMM do, yyyy`.
pub fn title(z: i64) -> String {
    let (y, m, d) = civil(z);
    format!("{} {}, {y}", MONTHS[m as usize - 1], ordinal(d))
}

/// Moves every day written in `text` (`2026-12-10`, `2026_12_10`, `Dec 10th, 2026`, and the weekday after
/// `<date `) by `delta` days.
pub fn shift(text: &str, delta: i64) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some((day, len, sep)) = numeric(rest) {
            let moved = day + delta;
            out.push_str(&iso(moved, sep));
            rest = &rest[len..];
            if out.len() >= 11 && out[..out.len() - 10].ends_with('<') && rest.starts_with(' ') && rest.len() >= 4 {
                out.push(' ');
                out.push_str(WEEKDAYS[moved.rem_euclid(7) as usize]);
                rest = &rest[4..];
            }
        } else if let Some((day, len)) = worded(rest) {
            out.push_str(&title(day + delta));
            rest = &rest[len..];
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

fn numeric(s: &str) -> Option<(i64, usize, char)> {
    let b = s.as_bytes();
    if b.len() < 10 || !matches!(b[4], b'-' | b'_') || b[7] != b[4] {
        return None;
    }
    if ![0, 1, 2, 3, 5, 6, 8, 9].iter().all(|&i| b[i].is_ascii_digit()) {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s[r].parse::<u32>().unwrap();
    Some((days(n(0..4) as i64, n(5..7), n(8..10)), 10, b[4] as char))
}

fn worded(s: &str) -> Option<(i64, usize)> {
    let m = MONTHS.iter().position(|m| s.starts_with(m))?;
    let rest = s[3..].strip_prefix(' ')?;
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    let d: u32 = rest[..digits].parse().ok()?;
    let tail = rest.get(digits..)?.strip_prefix(&ordinal(d)[digits..])?.strip_prefix(", ")?;
    let y: i64 = tail.get(..4)?.parse().ok()?;
    Some((days(y, m as u32 + 1, d), s.len() - tail.len() + 4))
}
