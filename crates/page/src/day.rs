//! Days, and how they are written after the patterns of the settings file ("MMM do, yyyy").
use crate::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
pub struct Day {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

/// A time as the clock of the device shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
pub struct Moment {
    pub day: Day,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl Moment {
    /// `2026-07-07 Tue 14:30:05`.
    pub(crate) fn as_said(self, seconds: bool) -> String {
        let mut text = format!("{} {:02}:{:02}", self.day.as_said("yyyy-MM-dd E"), self.hour, self.minute);
        if seconds {
            text.push_str(&format!(":{:02}", self.second));
        }
        text
    }
    /// `2026-11-07T13:37Z`, of a time in UTC (11).
    pub fn as_sent(self) -> String {
        format!("{}T{:02}:{:02}Z", self.day.as_said("yyyy-MM-dd"), self.hour, self.minute)
    }
    /// Since some fixed time.
    pub fn seconds(self) -> i64 {
        ((self.day.count() * 24 + i64::from(self.hour)) * 60 + i64::from(self.minute)) * 60 + i64::from(self.second)
    }
    /// So many seconds later, or earlier; `None` outside the years 1 to 9999.
    pub fn later(self, seconds: i64) -> Option<Self> {
        let all = self.seconds().checked_add(seconds)?;
        let day = self.day.later(all.div_euclid(86_400) - self.day.count())?;
        let rest = all.rem_euclid(86_400);
        Some(Moment { day, hour: (rest / 3600) as u8, minute: (rest / 60 % 60) as u8, second: (rest % 60) as u8 })
    }
}

pub(crate) const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
pub(crate) const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
/// Read whatever the settings say.
const ALWAYS_READ: [&str; 3] = ["MMM do, yyyy", "yyyy-MM-dd", "yyyy_MM_dd"];

impl Day {
    pub const MIN: Day = Day { year: 0, month: 1, day: 1 };
    pub const MAX: Day = Day { year: 9999, month: 12, day: 31 };

    /// `None` for a day that no calendar has.
    pub fn new(year: u16, month: u8, day: u8) -> Option<Self> {
        let days = match month {
            2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => return None,
        };
        (1..=days).contains(&day).then_some(Day { year, month, day })
    }

    /// Days since 1 March of the year 0.
    pub(crate) fn count(self) -> i64 {
        let (year, month) = (i64::from(self.year) - i64::from(self.month < 3), (i64::from(self.month) + 9) % 12);
        365 * year + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + i64::from(self.day) - 1
    }

    /// The day `n` days later.
    pub fn plus(self, n: i64) -> Self {
        let wanted = self.count() + n;
        let mut year = u16::try_from(wanted * 400 / 146_097).unwrap_or(0);
        while (Day { year: year + 1, month: 1, day: 1 }).count() <= wanted {
            year += 1;
        }
        let first = |month| Day { year, month, day: 1 };
        let month = (1..=12).rev().find(|&m| first(m).count() <= wanted).unwrap_or(1);
        Day { day: (wanted - first(month).count() + 1).clamp(1, 31) as u8, ..first(month) }
    }

    /// So many days later, or earlier; `None` outside the years 1 to 9999.
    pub fn later(self, days: i64) -> Option<Self> {
        let wanted = self.count().checked_add(days)?;
        let all = Day { year: 1, month: 1, day: 1 }.count()..=Day { year: 9999, month: 12, day: 31 }.count();
        all.contains(&wanted).then(|| self.plus(days))
    }

    /// The same day of a later or earlier month, or the last one that it has; `None` outside the years 1 to 9999.
    pub fn months_later(self, months: i64) -> Option<Self> {
        let all = (i64::from(self.year) * 12 + i64::from(self.month) - 1).checked_add(months)?;
        let year = u16::try_from(all.div_euclid(12)).ok().filter(|y| (1..=9999).contains(y))?;
        (1..=self.day).rev().find_map(|day| Day::new(year, all.rem_euclid(12) as u8 + 1, day))
    }

    pub fn days_since(self, other: Day) -> i64 {
        self.count() - other.count()
    }

    pub(crate) fn weekday(self) -> &'static str {
        WEEKDAYS[(self.count() + 2).rem_euclid(7) as usize]
    }

    /// Written after a pattern.
    pub fn as_said(self, pattern: &str) -> String {
        let month = MONTHS[usize::from(self.month) - 1];
        let mut text = String::new();
        for piece in pieces(pattern) {
            match piece {
                "yyyy" | "y" => text.push_str(&format!("{:04}", self.year)),
                "MMMM" => text.push_str(month),
                "MMM" => text.push_str(&month[..3]),
                "MM" => text.push_str(&format!("{:02}", self.month)),
                "M" => text.push_str(&self.month.to_string()),
                "dd" => text.push_str(&format!("{:02}", self.day)),
                "d" => text.push_str(&self.day.to_string()),
                "do" => text.push_str(&format!("{}{}", self.day, ordinal(self.day))),
                "EEEE" => text.push_str(self.weekday()),
                "E" | "EE" | "EEE" => text.push_str(&self.weekday()[..3]),
                other => text.push_str(other),
            }
        }
        text
    }

    /// The day a text says after a pattern, in any letter case.
    pub fn read(text: &str, pattern: &str) -> Option<Self> {
        let text = text.trim().to_lowercase();
        let (mut year, mut month, mut day) = (None, None, None);
        let mut rest = text.as_str();
        for piece in pieces(pattern) {
            let mut number = |most: usize| {
                let len = rest.bytes().take(most).take_while(u8::is_ascii_digit).count();
                let number = rest[..len].parse::<u16>().ok()?;
                rest = &rest[len..];
                Some(number)
            };
            match piece {
                "yyyy" | "y" => year = Some(number(4)?),
                "MM" | "M" => month = Some(number(2)?),
                "dd" | "d" => day = Some(number(2)?),
                "do" => {
                    day = Some(number(2)?);
                    rest = rest.get(2..)?;
                }
                "MMM" | "MMMM" => {
                    let said = |name: &str| if piece == "MMM" { 3 } else { name.len() };
                    let is_said = |name: &str| {
                        rest.get(..said(name)).is_some_and(|text| text.eq_ignore_ascii_case(&name[..said(name)]))
                    };
                    let found = MONTHS.iter().position(|name| is_said(name))?;
                    rest = &rest[said(MONTHS[found])..];
                    month = Some(found as u16 + 1);
                }
                "E" | "EE" | "EEE" => rest = rest.get(3..)?,
                "EEEE" => rest = WEEKDAYS.iter().find_map(|name| rest.strip_prefix(&name.to_lowercase()))?,
                other => rest = rest.strip_prefix(&other.to_lowercase())?,
            }
        }
        let found = Day::new(year?, u8::try_from(month?).ok()?, u8::try_from(day?).ok()?)?;
        (found.as_said(pattern).to_lowercase() == text).then_some(found) // so "10st" and a wrong weekday are none
    }

    /// All ways to write it as a name: those that `named` reads.
    pub fn spellings(self, pattern: &str) -> Vec<String> {
        std::iter::once(pattern).chain(ALWAYS_READ).map(|p| self.as_said(p)).collect()
    }

    /// The name it has as a page.
    pub fn name(self, settings: &Settings) -> String {
        self.as_said(&settings.day_title)
    }

    /// The day a name means, if one: after the pattern of the graph or one of those that are always read.
    pub fn named(name: &str, pattern: &str) -> Option<Self> {
        if !name.bytes().any(|b| b.is_ascii_digit()) {
            return None;
        }
        std::iter::once(pattern).chain(ALWAYS_READ).find_map(|p| Day::read(name, p))
    }
}

/// The date that a property's value is: `2026-03-09`, `2026-03-09 14:30` or one link to a day (chapter 05). And: does it
/// say a time?
pub fn date_in(value: &str, day_title: &str) -> Option<(Moment, bool)> {
    let value = value.trim();
    let midnight = |day| Moment { day, hour: 0, minute: 0, second: 0 };
    if let Some(name) = value.strip_prefix("[[").and_then(|v| v.strip_suffix("]]")) {
        return Some((midnight(Day::named(name, day_title)?), false));
    }
    let Some((day, time)) = value.split_once(' ') else {
        return Some((midnight(Day::read(value, "yyyy-MM-dd")?), false));
    };
    let two = |text: &str| text.parse::<u8>().ok().filter(|_| text.len() == 2 && !text.starts_with('+'));
    let (hour, minute) = time.split_once(':')?;
    let (hour, minute) = (two(hour).filter(|h| *h < 24)?, two(minute).filter(|m| *m < 60)?);
    Some((Moment { day: Day::read(day, "yyyy-MM-dd")?, hour, minute, second: 0 }, true))
}

/// Can every day be told by this pattern, and in a name that a file can have?
pub(crate) fn is_usable(pattern: &str) -> bool {
    let has = |any: &[&str]| pieces(pattern).any(|p| any.contains(&p));
    let known = |p: &str| {
        let first = p.chars().next().unwrap_or(' ');
        !matches!(first, 'y' | 'M' | 'd' | 'E' | 'a'..='z' | 'A'..='Z')
            || ["yyyy", "y", "MMMM", "MMM", "MM", "M", "dd", "d", "do", "EEEE", "EEE", "EE", "E"].contains(&p)
    };
    pattern.len() <= 100
        && has(&["yyyy", "y"])
        && has(&["MMMM", "MMM", "MM", "M"])
        && has(&["dd", "d", "do"])
        && pieces(pattern).all(known)
}

/// The pattern as letters that mean something and signs between them.
fn pieces(pattern: &str) -> impl Iterator<Item = &str> {
    let mut rest = pattern;
    std::iter::from_fn(move || {
        let first = rest.chars().next()?;
        let same = rest.len() - rest.trim_start_matches(first).len();
        let len = match first {
            'd' if rest.starts_with("do") => 2,
            _ if first.is_ascii_alphabetic() => same,
            _ => first.len_utf8(),
        };
        let piece;
        (piece, rest) = rest.split_at(len);
        Some(piece)
    })
}

fn ordinal(day: u8) -> &'static str {
    match day {
        11..=13 => "th",
        _ if day % 10 == 1 => "st",
        _ if day % 10 == 2 => "nd",
        _ if day % 10 == 3 => "rd",
        _ => "th",
    }
}
