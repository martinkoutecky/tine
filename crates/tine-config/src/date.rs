//! Journal dates and compiled Logseq filename/title formats. E/EE/EEE render
//! abbreviated weekdays and EEEE full names; parsing also accepts old Tine
//! one/two-letter weekday titles. Cost is O(pattern + title), without file I/O.

use tine_base::key_fold::PageKey;

/// A calendar date as (year, month, day). Stored as an ordinal key `yyyymmdd`
/// for cheap sorting/comparison.
#[deny(missing_docs)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct JournalDate {
    /// Gregorian year.
    pub year: i32,
    /// Month, normally 1 through 12.
    pub month: u32,
    /// Day of month, normally 1 through 31.
    pub day: u32,
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const FULL_YEAR_WIDTH: usize = 4;

fn is_full_year_width(digits: usize) -> bool {
    digits == FULL_YEAR_WIDTH
}

impl JournalDate {
    /// Encode this date as `yyyymmdd` for `Day` and journal indexes.
    pub fn ordinal_key(&self) -> i64 {
        self.year as i64 * 10000 + self.month as i64 * 100 + self.day as i64
    }

    /// Parse a display title in the default `MMM do, yyyy` format, e.g.
    /// "Jan 1st, 2022" or "Jun 14th, 2026". Returns `None` if it doesn't match.
    pub fn from_title(title: &str) -> Option<JournalDate> {
        default_title().parse(title.trim())
    }

    /// Parse `yyyy_MM_dd` or `yyyy-MM-dd` with exactly four ASCII year
    /// digits and ASCII-digit month/day fields. Returns `None` if it isn't a date.
    pub fn from_file_stem(stem: &str) -> Option<JournalDate> {
        let sep = if stem.contains('_') { '_' } else { '-' };
        let (y, rest) = stem.split_once(sep)?;
        let (m, d) = rest.split_once(sep)?;
        if !is_full_year_width(y.len())
            || ![y, m, d]
                .into_iter()
                .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        {
            return None;
        }
        Self::checked(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)
    }

    /// Parse a strict ten-byte ISO date `yyyy-MM-dd` (no underscores, signs,
    /// or unpadded fields). Shared by property date atoms and planning dates.
    pub fn from_iso(s: &str) -> Option<JournalDate> {
        let b = s.as_bytes();
        (b.len() == 10 && b[4] == b'-' && b[7] == b'-')
            .then(|| Self::from_file_stem(s))
            .flatten()
    }

    fn checked(year: i32, month: u32, day: u32) -> Option<JournalDate> {
        ((1..=12).contains(&month) && day > 0 && day <= days_in_month(year, month))
            .then_some(JournalDate { year, month, day })
    }

    /// Build from an ordinal key (`yyyymmdd`).
    pub fn from_ordinal(key: i64) -> JournalDate {
        JournalDate {
            year: (key / 10000) as i32,
            month: ((key / 100) % 100) as u32,
            day: (key % 100) as u32,
        }
    }

    /// Validate and build from an ordinal key (`yyyymmdd`).
    pub fn try_from_ordinal(key: i64) -> Option<JournalDate> {
        if !(101..=99991231).contains(&key) {
            return None;
        }
        Self::checked(
            (key / 10000) as i32,
            ((key / 100) % 100) as u32,
            (key % 100) as u32,
        )
    }

    /// Days since 1970-01-01 (proleptic Gregorian; Hinnant's algorithm).
    pub fn to_days(&self) -> i64 {
        tine_base::civil::days_from_civil(self.year, self.month, self.day)
    }
    /// Convert days since 1970-01-01 back to a Gregorian date.
    pub fn from_days(z: i64) -> JournalDate {
        let (year, month, day) = tine_base::civil::civil_from_days(z);
        JournalDate { year, month, day }
    }

    /// Add signed calendar days and return the resulting date.
    pub fn add_days(&self, n: i64) -> JournalDate {
        JournalDate::from_days(self.to_days() + n)
    }
    /// Add `n` months, carrying into years and clamping the day to month length.
    pub fn add_months(&self, n: i64) -> JournalDate {
        let total = (self.month as i64 - 1) + n;
        let year = self.year as i64 + total.div_euclid(12);
        let month = (total.rem_euclid(12) + 1) as u32;
        let day = self.day.min(days_in_month(year as i32, month));
        JournalDate {
            year: year as i32,
            month,
            day,
        }
    }

    /// The device's current UTC offset (minutes east of UTC) and the instant it
    /// was sampled, read through the same time-zone source as `JournalDate::today`.
    /// The frontend corrects its own wall clock by this (GH #607): a WebView's
    /// bundled ICU can carry older zone rules than the OS, and the two sides then
    /// disagree about the calendar day near midnight.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn local_utc_offset_now() -> (i32, i64) {
        let now = chrono::Local::now();
        (now.offset().local_minus_utc() / 60, now.timestamp_millis())
    }

    /// Default display title, e.g. "Jun 14th, 2026".
    pub fn title(&self) -> String {
        let month = MONTHS
            .get((self.month - 1) as usize)
            .copied()
            .unwrap_or("?");
        format!("{} {}, {}", month, ordinal(self.day), self.year)
    }

    /// Default journal file stem, e.g. "2026_06_14" (round-trips `from_file_stem`).
    pub fn file_stem(&self) -> String {
        format!("{:04}_{:02}_{:02}", self.year, self.month, self.day)
    }
}

impl crate::date::JournalDate {
    /// Today's date in the device's local civil calendar.  Journal membership,
    /// relative queries, and their date-keyed caches must all agree on this
    /// boundary; UTC epoch days split those user-facing meanings near midnight.
    pub fn today() -> Self {
        use chrono::{Datelike, Local};
        let now = Local::now();
        Self {
            year: now.year(),
            month: now.month(),
            day: now.day(),
        }
    }
}

/// UTC backup directory stamp in `YYYY-MM-DD_HH-MM-SS` form.
pub fn utc_backup_stamp() -> String {
    use std::time::UNIX_EPOCH;
    let secs = tine_base::clock::system_now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let date = crate::date::JournalDate::from_days(days);
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        date.year,
        date.month,
        date.day,
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

fn is_leap(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}
fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(y) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

fn ordinal(n: u32) -> String {
    let suffix = match (n % 10, n % 100) {
        (1, 11) | (2, 12) | (3, 13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

// ===== Configurable journal date formats (cljs-time / Joda subset) =====
//
// Logseq stores two `config.edn` formats: `:journal/file-name-format` (the .md
// filename, default `yyyy_MM_dd`) and `:journal/page-title-format` (the display
// title, default `MMM do, yyyy`). To "just work" on a foreign graph we parse a
// journal name against the user's formats AND a few safe defaults (mirrors OG's
// `safe-journal-title-formatters`), and render new titles/filenames in the
// user's format.

const DEFAULT_FILE_FORMAT: &str = "yyyy_MM_dd";
pub(crate) const DEFAULT_TITLE_FORMAT: &str = "MMM do, yyyy";

fn effective_title_format(title_fmt: Option<&str>) -> &str {
    title_fmt
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_TITLE_FORMAT)
}

fn default_title() -> &'static Format {
    let default = JournalFormat::shared_default();
    &default.parse_list[default.title_at]
}

pub(crate) fn parse_title_with(title_fmt: Option<&str>, s: &str) -> Option<JournalDate> {
    if !s.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    let s = PageKey::boundary(s);
    match effective_title_format(title_fmt) {
        DEFAULT_TITLE_FORMAT => default_title().parse(s),
        pat => Format::compile(PageKey::boundary(pat)).parse(s),
    }
}

/// The largest relative offset a date token may carry, in years (and the same
/// span in days, weeks and months). Beyond it [`RelativeDate::parse`] returns
/// [`RelativeDate::OutOfRange`].
pub const MAX_DATE_OFFSET_YEARS: i64 = 10_000;

/// A clock-relative date token: `today`/`now`/`yesterday`/`tomorrow`, or a
/// bounded `[+|-]N[dwmy]` offset. Composes with [`JournalFormat::parse_written`]
/// in [`JournalFormat::resolve_token`].
#[deny(missing_docs)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelativeDate {
    /// Day offset (`today`/`now` = 0, `yesterday` = -1, `tomorrow` = +1, `[+|-]N[dw]`).
    Days(i64),
    /// Month offset (`[+|-]N[my]`).
    Months(i64),
    /// Relative offset past ±[`MAX_DATE_OFFSET_YEARS`] years (diagnosed by parsers).
    OutOfRange,
}

impl RelativeDate {
    /// Parse a trimmed relative date token. `None` for any non-relative text.
    pub fn parse(tok: &str) -> Option<RelativeDate> {
        let t = tok.trim();
        for (keyword, offset) in [("today", 0), ("now", 0), ("yesterday", -1), ("tomorrow", 1)] {
            if t.eq_ignore_ascii_case(keyword) {
                return Some(Self::Days(offset));
            }
        }
        let (sign, rest) = match t.as_bytes().first()? {
            b'+' => (1i64, &t[1..]),
            b'-' => (-1i64, &t[1..]),
            _ => (1i64, t),
        };
        let (months, scale, max) = match rest.as_bytes().last()? {
            b'd' => (false, 1, MAX_DATE_OFFSET_YEARS * 366),
            b'w' => (false, 7, MAX_DATE_OFFSET_YEARS * 53),
            b'm' => (true, 1, MAX_DATE_OFFSET_YEARS * 12),
            b'y' => (true, 12, MAX_DATE_OFFSET_YEARS),
            _ => return None,
        };
        let digits = &rest[..rest.len() - 1];
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        Some(match digits.parse::<i64>() {
            Ok(n) if n <= max && months => Self::Months(sign * n * scale),
            Ok(n) if n <= max => Self::Days(sign * n * scale),
            _ => Self::OutOfRange,
        })
    }

    /// Resolve against `today`. `None` for [`RelativeDate::OutOfRange`].
    pub fn resolve(self, today: JournalDate) -> Option<JournalDate> {
        match self {
            Self::Days(n) => Some(today.add_days(n)),
            Self::Months(n) => Some(today.add_months(n)),
            Self::OutOfRange => None,
        }
    }

    /// Whether this token resolves against `today`.
    pub fn reads_today(self) -> bool {
        !matches!(self, Self::OutOfRange)
    }
}

const MONTHS_FULL: [&str; 12] = [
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
const WEEKDAYS_FULL: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const WEEKDAYS_ABBR: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const WEEKDAYS_2: [&str; 7] = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];
const WEEKDAYS_1: [&str; 7] = ["S", "M", "T", "W", "T", "F", "S"];

#[derive(Clone, Debug)]
enum Tok {
    Lit(String),
    Year(u8),        // 4 = yyyy, 2 = yy, 1 = y (variable)
    MonthNum(bool),  // true = MM (padded), false = M
    MonthName(bool), // true = MMMM (full), false = MMM (abbr)
    DayNum(bool),    // true = dd, false = d
    DayOrd,          // do  -> "1st"
    Weekday(u8),     // 1..=4  (E .. EEEE); value is ignored on parse
}

/// A compiled cljs-time / Joda-style date pattern (the subset Logseq uses).
#[deny(missing_docs)]
#[derive(Clone, Debug)]
pub struct Format {
    toks: Vec<Tok>,
}

/// The most width renderings one journal pattern may contribute to
/// [`JournalFormat::accepted_stems`] (GH #863 D3): an upper bound on the product
/// of each numeric field's possible widths, so a pattern that repeats fields
/// cannot make an absent-day lookup allocate or stat exponentially many names.
const WIDTH_RENDERINGS_MAX: usize = 16;
impl Format {
    pub(crate) fn title_refusal(&self) -> Option<crate::JournalTitleFormatRefusal> {
        use crate::JournalTitleFormatRefusal::*;

        // Century twins, the two readings of glued month/day fields, a leap
        // day, and the end of the year. Use this pattern alone: filename
        // patterns can read the same spelling as another day.
        const PROBE_DAYS: [i64; 6] = [19261102, 20261102, 20260111, 20261101, 20240229, 20261231];
        if PROBE_DAYS
            .into_iter()
            .map(JournalDate::from_ordinal)
            .all(|day| self.parse(&self.format(day)) == Some(day))
        {
            return None;
        }

        let (mut has_year, mut has_full_year, mut has_month, mut has_day) =
            (false, false, false, false);
        for token in &self.toks {
            match token {
                Tok::Year(1 | 4) => {
                    has_year = true;
                    has_full_year = true;
                }
                Tok::Year(2) => has_year = true,
                Tok::MonthNum(_) | Tok::MonthName(_) => has_month = true,
                Tok::DayNum(_) | Tok::DayOrd => has_day = true,
                _ => {}
            }
        }
        Some(if !has_year {
            MissingYear
        } else if !has_full_year {
            ShortYear
        } else if !has_month || !has_day {
            MissingMonthOrDay
        } else {
            AmbiguousDay
        })
    }

    pub fn compile(pat: &str) -> Format {
        let b: Vec<char> = pat.chars().collect();
        let starts = |i: usize, s: &str| -> bool {
            let sc: Vec<char> = s.chars().collect();
            i + sc.len() <= b.len() && b[i..i + sc.len()] == sc[..]
        };
        let mut toks = Vec::new();
        let mut lit = String::new();
        let mut i = 0;
        macro_rules! flush {
            () => {
                if !lit.is_empty() {
                    toks.push(Tok::Lit(std::mem::take(&mut lit)));
                }
            };
        }
        while i < b.len() {
            // Longest field token wins; anything else is literal text.
            let (tok, len) = if starts(i, "yyyy") {
                (Some(Tok::Year(4)), 4)
            } else if starts(i, "yy") {
                (Some(Tok::Year(2)), 2)
            } else if starts(i, "y") {
                (Some(Tok::Year(1)), 1)
            } else if starts(i, "MMMM") {
                (Some(Tok::MonthName(true)), 4)
            } else if starts(i, "MMM") {
                (Some(Tok::MonthName(false)), 3)
            } else if starts(i, "MM") {
                (Some(Tok::MonthNum(true)), 2)
            } else if starts(i, "M") {
                (Some(Tok::MonthNum(false)), 1)
            } else if starts(i, "dd") {
                (Some(Tok::DayNum(true)), 2)
            } else if starts(i, "do") {
                (Some(Tok::DayOrd), 2)
            } else if starts(i, "d") {
                (Some(Tok::DayNum(false)), 1)
            } else if starts(i, "EEEE") {
                (Some(Tok::Weekday(4)), 4)
            } else if starts(i, "EEE") {
                (Some(Tok::Weekday(3)), 3)
            } else if starts(i, "EE") {
                (Some(Tok::Weekday(2)), 2)
            } else if starts(i, "E") {
                (Some(Tok::Weekday(1)), 1)
            } else {
                (None, 0)
            };
            match tok {
                Some(t) => {
                    flush!();
                    toks.push(t);
                    i += len;
                }
                None => {
                    lit.push(b[i]);
                    i += 1;
                }
            }
        }
        flush!();
        Format { toks }
    }

    pub fn format(&self, d: JournalDate) -> String {
        let dow = (d.to_days().rem_euclid(7) + 4).rem_euclid(7) as usize; // 0 = Sunday
        let mi = (d.month.max(1) - 1) as usize % 12;
        let mut out = String::new();
        for t in &self.toks {
            match t {
                Tok::Lit(s) => out.push_str(s),
                Tok::Year(4) => out.push_str(&format!("{:04}", d.year)),
                Tok::Year(2) => out.push_str(&format!("{:02}", d.year.rem_euclid(100))),
                Tok::Year(_) => out.push_str(&d.year.to_string()),
                Tok::MonthNum(true) => out.push_str(&format!("{:02}", d.month)),
                Tok::MonthNum(false) => out.push_str(&d.month.to_string()),
                Tok::MonthName(true) => out.push_str(MONTHS_FULL[mi]),
                Tok::MonthName(false) => out.push_str(MONTHS[mi]),
                Tok::DayNum(true) => out.push_str(&format!("{:02}", d.day)),
                Tok::DayNum(false) => out.push_str(&d.day.to_string()),
                Tok::DayOrd => out.push_str(&ordinal(d.day)),
                Tok::Weekday(4) => out.push_str(WEEKDAYS_FULL[dow]),
                Tok::Weekday(_) => out.push_str(WEEKDAYS_ABBR[dow]),
            }
        }
        out
    }

    pub fn parse(&self, s: &str) -> Option<JournalDate> {
        let mut cs = Vec::with_capacity(s.len());
        cs.extend(s.chars());
        self.parse_chars(&cs)
    }

    /// [`Self::format`] of `d` with each numeric field at every width
    /// the reader accepts (e.g. `2026-11-1` beside `2026-11-01`).
    /// A `yyyy` field has one width. Names, ordinal
    /// suffixes and literals as `format` writes them. The product of each
    /// numeric field's widths: 2 for a month or day below 10, 1 for a year
    /// past 999, so at most 4 for a pattern with one year, month and day
    /// field. Not checked to parse back.
    fn renderings_by_width(&self, d: JournalDate) -> Vec<String> {
        // A numeric field's value and the most digits the parser reads for it.
        let field = |t: &Tok| match t {
            Tok::Year(4) => None,
            Tok::Year(2) => Some((d.year.rem_euclid(100), 2)),
            Tok::Year(_) => Some((d.year, 4)),
            Tok::MonthNum(_) => Some((d.month as i32, 2)),
            Tok::DayNum(_) | Tok::DayOrd => Some((d.day as i32, 2)),
            _ => None,
        };
        // A format may repeat numeric fields (config accepts "yyyy-MM-dd M M M …"),
        // and each occurrence multiplies the product: past the bound the pattern
        // contributes nothing here, and only its ordinary spelling is tried.
        let within = self.toks.iter().try_fold(1usize, |n, t| {
            let widths = field(t).map_or(1, |(value, max)| {
                let digits = value.to_string().len();
                max.max(digits) - digits + 1
            });
            Some(n * widths).filter(|&n| n <= WIDTH_RENDERINGS_MAX)
        });
        if within.is_none() {
            return Vec::new();
        }
        let mut out = vec![String::new()];
        for t in &self.toks {
            let (value, max) = field(t).unwrap_or((-1, 0));
            let single = Format {
                toks: vec![t.clone()],
            };
            let pieces: Vec<String> = if value < 0 {
                vec![single.format(d)]
            } else {
                let suffix = if matches!(t, Tok::DayOrd) {
                    &ordinal(d.day)[value.to_string().len()..]
                } else {
                    ""
                };
                let digits = value.to_string().len();
                (digits..=max.max(digits))
                    .map(|width| format!("{value:0width$}{suffix}"))
                    .collect()
            };
            out = (out.iter())
                .flat_map(|head| pieces.iter().map(move |piece| format!("{head}{piece}")))
                .collect();
        }
        out
    }

    /// [`Self::parse`] over already-decoded characters, so a caller trying
    /// several formats decodes the name once.
    fn parse_chars(&self, cs: &[char]) -> Option<JournalDate> {
        let mut i = 0usize;
        let (mut year, mut month, mut day) = (None, None, None);
        for t in &self.toks {
            match t {
                Tok::Lit(lit) => {
                    for character in lit.chars() {
                        if cs.get(i) != Some(&character) {
                            return None;
                        }
                        i += 1;
                    }
                }
                Tok::Year(2) => year = Some(2000 + take_digits(cs, &mut i, 2)? as i32),
                Tok::Year(width) => {
                    let start = i;
                    let value = take_digits(cs, &mut i, FULL_YEAR_WIDTH)? as i32;
                    if *width == 4 && !is_full_year_width(i - start) {
                        return None;
                    }
                    year = Some(value);
                }
                Tok::MonthNum(_) => month = Some(take_digits(cs, &mut i, 2)? as u32),
                Tok::MonthName(_) => {
                    let (idx, len) = match_name(cs, i, &[&MONTHS_FULL[..], &MONTHS[..]])?;
                    month = Some(idx as u32 + 1);
                    i += len;
                }
                Tok::DayNum(_) => day = Some(take_digits(cs, &mut i, 2)? as u32),
                Tok::DayOrd => {
                    day = Some(take_digits(cs, &mut i, 2)? as u32);
                    take_ordinal_suffix(cs, &mut i)?;
                }
                Tok::Weekday(_) => {
                    let (_, len) = match_name(
                        cs,
                        i,
                        &[
                            &WEEKDAYS_FULL[..],
                            &WEEKDAYS_ABBR[..],
                            &WEEKDAYS_2[..],
                            &WEEKDAYS_1[..],
                        ],
                    )?;
                    i += len;
                }
            }
        }
        if i != cs.len() {
            return None;
        }
        JournalDate::checked(year?, month?, day?)
    }
}

/// What [`Format::compile`] does with a pattern part it does not support.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum UnsupportedHandling {
    /// Letters Tine writes, and expects when reading, verbatim.
    Literal,
    /// A run of `y`, `M`, `d` or `E` Tine reads as several shorter fields.
    ShorterFields,
    /// Quoted text: Tine keeps the quote marks and reads letters inside as fields.
    Quoted,
}

/// A pattern part, as Logseq's cljs-time tokenises it, that Tine does not
/// render or read the way Logseq does.
#[deny(missing_docs)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct UnsupportedToken {
    /// The part exactly as written, quote marks included.
    pub(super) text: String,
    /// What Tine does with it instead.
    pub(super) handling: UnsupportedHandling,
}

/// The parts of `pattern` that [`Format::compile`] does not interpret as
/// Logseq does, in pattern order. Detection only: `compile` is unchanged.
/// Tokenises like cljs-time `internal/parse.cljs` `read-pattern` (logseq fork
/// 5704fbf, pinned by OG `deps.edn`): `'` starts quoted text up to the next `'`
/// (`''` is one quote), an ASCII letter starts a run of that same letter, and
/// anything else starts a literal run up to the next ASCII letter or `'`.
/// Supported runs are the ones `compile` reads as one field (`y yy yyyy M MM
/// MMM MMMM d dd E EE EEE EEEE`, and `o` straight after a single `d`); literal
/// runs are supported. O(pattern).
pub(super) fn unsupported_tokens(pattern: &str) -> Vec<UnsupportedToken> {
    let cs: Vec<char> = pattern.chars().collect();
    let mut out = Vec::new();
    let mut previous = String::new();
    let mut i = 0;
    while i < cs.len() {
        let start = i;
        let first = cs[i];
        i += 1;
        let handling = if first == '\'' {
            if cs.get(i) == Some(&'\'') {
                i += 1;
            } else {
                while i < cs.len() && cs[i] != '\'' {
                    i += 1;
                }
                i = (i + 1).min(cs.len());
            }
            Some(UnsupportedHandling::Quoted)
        } else if first.is_ascii_alphabetic() {
            while i < cs.len() && cs[i] == first {
                i += 1;
            }
            let run: String = cs[start..i].iter().collect();
            let supported = matches!(
                run.as_str(),
                "y" | "yy"
                    | "yyyy"
                    | "M"
                    | "MM"
                    | "MMM"
                    | "MMMM"
                    | "d"
                    | "dd"
                    | "E"
                    | "EE"
                    | "EEE"
                    | "EEEE"
            ) || (run == "o" && previous == "d");
            (!supported).then_some(if matches!(first, 'y' | 'M' | 'd' | 'E') {
                UnsupportedHandling::ShorterFields
            } else {
                UnsupportedHandling::Literal
            })
        } else {
            while i < cs.len() && !cs[i].is_ascii_alphabetic() && cs[i] != '\'' {
                i += 1;
            }
            None
        };
        previous = cs[start..i].iter().collect();
        if let Some(handling) = handling {
            out.push(UnsupportedToken {
                text: previous.clone(),
                handling,
            });
        }
    }
    out
}

/// Take up to `max` ASCII digits from `cs` starting at `*i`, advancing `*i`.
fn take_digits(cs: &[char], i: &mut usize, max: usize) -> Option<i64> {
    let start = *i;
    while *i < cs.len() && *i - start < max && cs[*i].is_ascii_digit() {
        *i += 1;
    }
    if *i == start {
        return None;
    }
    cs[start..*i].iter().try_fold(0i64, |value, digit| {
        value
            .checked_mul(10)?
            .checked_add((*digit as u8 - b'0') as i64)
    })
}

/// `do` requires an ordinal suffix, but OG cljs-time's parse-ordinal-suffix
/// accepts any of st/nd/rd/th without checking whether it matches the number.
fn take_ordinal_suffix(cs: &[char], i: &mut usize) -> Option<()> {
    for suffix in ["st", "nd", "rd", "th"] {
        if *i + 2 <= cs.len()
            && cs[*i..*i + 2]
                .iter()
                .zip(suffix.chars())
                .all(|(character, expected)| character.eq_ignore_ascii_case(&expected))
        {
            *i += 2;
            return Some(());
        }
    }
    None
}

/// Match the longest name (case-insensitive) from any table at position `i`;
/// returns `(index-within-its-table, chars-consumed)`.
fn match_name(cs: &[char], i: usize, tables: &[&[&str]]) -> Option<(usize, usize)> {
    let mut best: Option<(usize, usize)> = None;
    for table in tables {
        for (idx, name) in table.iter().enumerate() {
            let length = name.chars().count();
            if i + length <= cs.len() {
                let matches = cs[i..i + length]
                    .iter()
                    .zip(name.chars())
                    .all(|(character, expected)| character.eq_ignore_ascii_case(&expected));
                if matches && best.map_or(true, |(_, l)| length > l) {
                    best = Some((idx, length));
                }
            }
        }
    }
    best
}

/// The journal date formats for a graph: the user's filename + title patterns,
/// plus a fallback parse list so foreign/default journal files still resolve.
#[deny(missing_docs)]
#[derive(Clone, Debug)]
pub struct JournalFormat {
    file_pat: String,
    title_pat: String,
    /// Compiled raw patterns: `parse_list[0]` is `file_pat`, `parse_list[title_at]` is `title_pat`.
    parse_list: Vec<Format>,
    /// Key-boundary-reduced overrides for `file_pat` ([0]) and `title_pat` ([1]),
    /// compiled only when `key_boundary(pat) != pat` (e.g. `/dd.MM.yyyy/`).
    written_boundary: [Option<Format>; 2],
    /// The title pattern's place in `parse_list`, which the written reader tries first.
    title_at: usize,
}

impl JournalFormat {
    /// Build from config strings (`None`/empty → Logseq defaults). Supported
    /// field tokens are compiled; unrecognized characters become literals.
    /// This does not validate that a format can parse the dates it renders.
    pub fn new(file_fmt: Option<&str>, title_fmt: Option<&str>) -> JournalFormat {
        let file_pat = file_fmt
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_FILE_FORMAT)
            .to_string();
        let title_pat = effective_title_format(title_fmt).to_string();
        // THE list of date forms a name may be spelled in (the native list).
        // Deliberate Logseq deviation: Logseq
        // `page-name->map` tries title formats only; Tine also reads the
        // configured FILE-NAME format, so `[[22-10-2026]]` under
        // `dd-MM-yyyy` is that day's journal everywhere (link, Linked
        // References, queries, Upcoming, the frontend via wasm).
        let mut pats = Vec::new();
        for pattern in [
            file_pat.as_str(),
            title_pat.as_str(),
            DEFAULT_TITLE_FORMAT,
            "yyyy-MM-dd",
            DEFAULT_FILE_FORMAT,
        ] {
            if !pats.contains(&pattern) {
                pats.push(pattern);
            }
        }
        let title_at = pats.iter().position(|p| *p == title_pat).unwrap_or(0);
        let boundary = |pat: &str| {
            let reduced = PageKey::boundary(pat);
            (reduced != pat).then(|| Format::compile(reduced))
        };
        let written_boundary = [boundary(&file_pat), boundary(&title_pat)];
        JournalFormat {
            parse_list: pats.into_iter().map(Format::compile).collect(),
            written_boundary,
            title_at,
            file_pat,
            title_pat,
        }
    }

    /// Default Logseq formats (`yyyy_MM_dd` / `MMM do, yyyy`).
    pub fn default() -> JournalFormat {
        Self::new(None, None)
    }

    /// Cached default formats for `default_title()` inside this module.
    fn shared_default() -> &'static JournalFormat {
        static DEFAULT: std::sync::OnceLock<JournalFormat> = std::sync::OnceLock::new();
        DEFAULT.get_or_init(Self::default)
    }

    /// The stem reader: a physical `journals/` file stem, raw patterns with
    /// file-format priority (no boundary slash reduction). A `yyyy` field takes
    /// exactly four digits.
    pub fn parse_stem(&self, s: &str) -> Option<JournalDate> {
        self.parse_with(0, s, false)
    }

    /// The written reader: any human-authored text or page/link/title/CLI/query
    /// name. Factors through [`tine_base::key_fold::key_boundary`] on BOTH the
    /// input and the configured patterns, trying the configured title format
    /// first, then the configured file format, then `MMM do, yyyy`, `yyyy-MM-dd`,
    /// and `yyyy_MM_dd`. Zero allocations when `s` contains no ASCII digit.
    pub fn parse_written(&self, s: &str) -> Option<JournalDate> {
        self.parse_with(self.title_at, s, true)
    }

    /// Resolve a relative or calendar date token against `today`: first
    /// [`RelativeDate::parse`], then a strict ISO stem ([`JournalDate::from_iso`],
    /// the way stored `SCHEDULED` and date-property days are read), else
    /// [`Self::parse_written`]. The one reader for query bounds, timestamp day
    /// bounds, and template `<% date: … %>` tokens.
    pub fn resolve_token(&self, tok: &str, today: JournalDate) -> Option<JournalDate> {
        match RelativeDate::parse(tok) {
            Some(rel) => rel.resolve(today),
            None => JournalDate::from_iso(tok.trim()).or_else(|| self.parse_written(tok)),
        }
    }

    fn parse_with(&self, first: usize, s: &str, written: bool) -> Option<JournalDate> {
        if !s.bytes().any(|b| b.is_ascii_digit()) {
            return None;
        }
        let s = if written {
            PageKey::boundary(s)
        } else {
            s.trim()
        };
        // One pre-sized buffer for every format tried (I-25,
        // tests/og_p10_journal_date_cost.rs).
        let mut cs = Vec::with_capacity(s.len());
        cs.extend(s.chars());
        let rest = (0..self.parse_list.len()).filter(|i| *i != first);
        (std::iter::once(first).chain(rest)).find_map(|i| {
            let over = written
                .then(|| [0, self.title_at].iter().position(|&at| at == i))
                .flatten()
                .and_then(|slot| self.written_boundary[slot].as_ref());
            over.unwrap_or(&self.parse_list[i]).parse_chars(&cs)
        })
    }

    /// Every rendering of `d` in the parse list, deduplicated: the spellings
    /// of the day this format writes. Real names reached by a looser spelling
    /// (`2026-10-2`, `October 22nd, 2026`) are found by parsing them, not here.
    pub fn spellings(&self, d: JournalDate) -> Vec<String> {
        let mut out: Vec<String> = Vec::with_capacity(self.parse_list.len());
        for f in &self.parse_list {
            let s = f.format(d);
            if !out.contains(&s) {
                out.push(s);
            }
        }
        out
    }

    /// A spelling that names `d` itself: the first of [`Self::spellings`]
    /// that [`Self::parse_written`] reads back as `d`. A short year may read back
    /// as a different century. The title only when no spelling reads
    /// back (a format that misreads every fallback). O(parse list).
    pub fn identifying_spelling(&self, d: JournalDate) -> String {
        (self.spellings(d).into_iter())
            .find(|s| self.parse_written(s) == Some(d))
            .unwrap_or_else(|| self.title(d))
    }

    /// The names [`Self::parse_stem`] reads as `d` that differ from
    /// [`Self::spellings`] only in numeric field width (`2026-11-1`,
    /// `2026_11_01`), spellings first, deduplicated, each checked to parse
    /// back (a two-digit year outside 2000-2099 does not): where a file of the
    /// day may be found by name without listing a directory (GH #863 D3).
    /// Bounded by `renderings_by_width`: at most 4 per parse-list pattern
    /// with one year, month and day field, for a year past 999, and never more
    /// than `WIDTH_RENDERINGS_MAX` per pattern (a pattern whose width product
    /// would exceed it contributes only its ordinary spelling).
    /// Other accepted forms (a month name's other length, any ordinal
    /// suffix, another weekday, case, surrounding space) are not listed.
    pub fn accepted_stems(&self, d: JournalDate) -> Vec<String> {
        let widths = self
            .parse_list
            .iter()
            .flat_map(|f| f.renderings_by_width(d));
        let mut seen = std::collections::HashSet::new();
        let mut out: Vec<String> = Vec::new();
        for s in self.spellings(d).into_iter().chain(widths) {
            if !seen.contains(&s) && self.parse_stem(&s) == Some(d) {
                seen.insert(s.clone());
                out.push(s);
            }
        }
        out
    }

    /// A cheap necessary condition for `self.parse_stem(name) == Some(day)` (and
    /// `parse_written`, the same patterns): every
    /// accepted spelling reads the day of month and the year as contiguous
    /// ASCII digit runs (`Format::parse`: `d`/`dd`/`do` and `yy`/`yyyy`), so
    /// the name contains `day.day` and `day.year % 100` in decimal (a padded
    /// run contains the unpadded digits). Renders the needles once so a scan
    /// for one day's spellings can skip most names without calling [`Self::parse_written`].
    pub fn day_spelling_prefilter(day: JournalDate) -> impl Fn(&str) -> bool {
        let (dom, year) = (day.day.to_string(), day.year.rem_euclid(100).to_string());
        move |name| name.contains(dom.as_str()) && name.contains(year.as_str())
    }

    /// The kind of a link target no file, alias or reference claims: a
    /// journal iff the name is a date in this format. The one rule; the
    /// store's `link_target` and the frontend (through wasm) both call it.
    pub fn absent_link_is_journal(&self, name: &str) -> bool {
        self.parse_written(name).is_some()
    }

    /// Display title for a date, in the user's `:journal/page-title-format`.
    pub fn title(&self, d: JournalDate) -> String {
        self.parse_list[self.title_at].format(d)
    }

    /// Filename stem for a date, in the user's `:journal/file-name-format`.
    pub fn file_stem(&self, d: JournalDate) -> String {
        self.parse_list[0].format(d)
    }

    /// Whether `stem` names the canonical file of its day: a `yyyy_MM_dd` /
    /// `yyyy-MM-dd` date stem, or exactly the stem the configured
    /// `:journal/file-name-format` renders for the date it parses to. The one
    /// answer to "is this journal file the day's own file or a stray" — a
    /// configured-format file must never count as a stray of itself (C3 L05).
    pub fn is_canonical_stem(&self, stem: &str) -> bool {
        JournalDate::from_file_stem(stem).is_some()
            || self.parse_list[0]
                .parse(stem)
                .is_some_and(|d| self.writes_stem(d, stem))
    }

    /// Whether `stem` is exactly the file name this format writes for `day`:
    /// the one answer to "is this the day's preferred file" (claimant ranking).
    /// [`Self::is_canonical_stem`] builds on it and also admits the ISO and
    /// underscore stems, which are never strays but not the written name.
    pub fn writes_stem(&self, day: JournalDate, stem: &str) -> bool {
        self.parse_list[0].format(day) == stem
    }

    /// Configured page-title format string, including unsupported literals.
    pub fn title_format(&self) -> &str {
        &self.title_pat
    }
    /// Configured filename format string, including unsupported literals.
    pub fn file_format(&self) -> &str {
        &self.file_pat
    }
}

#[cfg(test)]
mod fmt_tests {
    use super::*;

    #[test]
    fn configured_file_stem_is_its_days_canonical_file() {
        for (pat, own, stray) in [
            ("dd-MM-yyyy", "24-06-2026", "Wednesday, 24-06-2026"),
            ("yyyyMMdd", "20260624", "Jun 24th, 2026"),
            ("yyyy.MM.dd", "2026.06.24", "Jun 24th, 2026"),
        ] {
            let f = JournalFormat::new(Some(pat), Some("EEEE, dd-MM-yyyy"));
            assert!(f.is_canonical_stem(own), "{pat}");
            assert!(f.is_canonical_stem("2026_06_24"), "{pat}");
            assert!(!f.is_canonical_stem(stray), "{pat}");
        }
    }

    fn d(y: i32, m: u32, day: u32) -> JournalDate {
        JournalDate {
            year: y,
            month: m,
            day,
        }
    }

    #[test]
    fn written_full_year_fields_require_four_digits() {
        let defaults = JournalFormat::default();
        let custom = JournalFormat::new(Some("dd.MM.yyyy"), Some("dd/MM/yyyy"));
        let mut actual = Vec::new();
        let mut expected = Vec::new();
        for year in ["6", "26", "126", "0026", "2026", "12026"] {
            let day = (year.len() == 4).then(|| d(year.parse().unwrap(), 11, 2));
            for (format, name) in [
                (&defaults, format!("{year}-11-02")),
                (&defaults, format!("{year}_11_02")),
                (&defaults, format!("Nov 2nd, {year}")),
                (&custom, format!("02.11.{year}")),
                (&custom, format!("02/11/{year}")),
            ] {
                actual.push((name.clone(), format.parse_stem(&name)));
                expected.push((name, day));
            }
        }
        assert_eq!(actual, expected);
    }

    #[test]
    fn variable_year_title_still_reads_a_short_year() {
        let config = crate::Config::parse(r#"{:journal/page-title-format "y-MM-dd"}"#);
        assert_eq!(
            config.journal_format().parse_stem("26-11-02"),
            Some(d(26, 11, 2))
        );
    }

    #[test]
    fn rejects_impossible_calendar_days() {
        for stem in ["2026_02_31", "2026-02-29", "2026_04_31"] {
            assert_eq!(JournalDate::from_file_stem(stem), None, "{stem}");
            assert_eq!(JournalFormat::default().parse_stem(stem), None, "{stem}");
        }
        assert_eq!(
            Format::compile("MMM do, yyyy").parse("Feb 31st, 2026"),
            None
        );
        assert_eq!(
            JournalDate::from_file_stem("2024_02_29"),
            Some(d(2024, 2, 29))
        );
    }

    #[test]
    fn format_roundtrips_common_patterns() {
        let cases = [
            ("yyyy_MM_dd", "2024_01_05"),
            ("yyyy-MM-dd", "2024-01-05"),
            ("dd-MM-yyyy", "05-01-2024"),
            ("MM/dd/yyyy", "01/05/2024"),
            ("dd.MM.yyyy", "05.01.2024"),
            ("yyyyMMdd", "20240105"),
            ("MMM do, yyyy", "Jan 5th, 2024"),
            ("MMMM do, yyyy", "January 5th, 2024"),
            ("do MMM yyyy", "5th Jan 2024"),
            ("yyyy年MM月dd日", "2024年01月05日"),
        ];
        for (pat, want) in cases {
            let f = Format::compile(pat);
            assert_eq!(f.format(d(2024, 1, 5)), want, "format {pat}");
            assert_eq!(f.parse(want), Some(d(2024, 1, 5)), "parse {pat} <- {want}");
        }
    }

    #[test]
    fn weekday_tokens_format_and_parse() {
        // 2024-01-05 is a Friday.
        let f = Format::compile("EEE, dd-MM-yyyy");
        assert_eq!(f.format(d(2024, 1, 5)), "Fri, 05-01-2024");
        assert_eq!(f.parse("Fri, 05-01-2024"), Some(d(2024, 1, 5)));
        let g = Format::compile("EEEE, yyyy/MM/dd");
        assert_eq!(g.format(d(2024, 1, 5)), "Friday, 2024/01/05");
        assert_eq!(g.parse("Friday, 2024/01/05"), Some(d(2024, 1, 5)));
    }

    #[test]
    fn ordinal_suffixes_parse() {
        let f = Format::compile("MMM do, yyyy");
        for (s, day) in [
            ("Jan 1st, 2024", 1),
            ("Jan 2nd, 2024", 2),
            ("Jan 3rd, 2024", 3),
            ("Jan 21st, 2024", 21),
            ("Jan 22nd, 2024", 22),
        ] {
            assert_eq!(f.parse(s), Some(d(2024, 1, day)));
        }
        assert_eq!(f.parse("Jan 1th, 2024"), Some(d(2024, 1, 1)));
        assert_eq!(f.parse("Jan 1, 2024"), None);
        assert_eq!(
            JournalDate::from_title("Jan 1th, 2024"),
            Some(d(2024, 1, 1))
        );
        assert_eq!(JournalDate::from_title("Jan 1, 2024"), None);
    }

    #[test]
    fn non_dates_reject() {
        let f = JournalFormat::default();
        for s in ["My Notes", "Project/Alpha", "2024-13-01", "hello world", ""] {
            assert_eq!(f.parse_stem(s), None, "should reject {s:?}");
        }
    }

    #[test]
    fn fallback_recognizes_default_and_custom() {
        // A graph configured for dd-MM-yyyy filenames still resolves an old
        // default-format file, and vice-versa.
        let custom = JournalFormat::new(Some("dd-MM-yyyy"), Some("MMM do, yyyy"));
        assert_eq!(custom.parse_stem("05-01-2024"), Some(d(2024, 1, 5))); // user's format
        assert_eq!(custom.parse_stem("2024_01_05"), Some(d(2024, 1, 5))); // legacy default file
        assert_eq!(custom.parse_stem("Jan 5th, 2024"), Some(d(2024, 1, 5))); // title ref
        assert_eq!(custom.file_stem(d(2024, 1, 5)), "05-01-2024");
    }

    #[test]
    fn a_date_token_reads_an_iso_stem_before_the_title() {
        // Review b7f414208/0ffd15c49 F1: a query bound is compared with stored
        // SCHEDULED and date-property days, which are read ISO-only, so a
        // `yyyy-MM-dd` token is that day even when the title format crosses it.
        let crossed = JournalFormat::new(None, Some("yyyy-dd-MM"));
        let today = d(2026, 12, 19);
        assert_eq!(
            crossed.resolve_token("2026-05-04", today),
            Some(d(2026, 5, 4))
        );
        assert_eq!(
            crossed.resolve_token(" 2026-05-04 ", today),
            Some(d(2026, 5, 4))
        );
        // Not a valid ISO day: the title reading still applies.
        assert_eq!(
            crossed.resolve_token("2026-19-12", today),
            Some(d(2026, 12, 19))
        );
        assert_eq!(crossed.resolve_token("today", today), Some(today));
    }

    #[test]
    fn the_written_reader_tries_the_title_format_first() {
        // Crossed formats: the file stem of Nov 4 is the title of April 11.
        let crossed = JournalFormat::new(Some("yyyy_MM_dd"), Some("yyyy_dd_MM"));
        assert_eq!(crossed.title(d(2026, 11, 4)), "2026_04_11");
        assert_eq!(crossed.parse_written("2026_04_11"), Some(d(2026, 11, 4)));
        assert_eq!(crossed.parse_stem("2026_04_11"), Some(d(2026, 4, 11)));
        assert_eq!(crossed.parse_written(" 2026_11_04 "), Some(d(2026, 4, 11)));
        // Under default formats the two orders accept the same spellings.
        let defaults = JournalFormat::default();
        for text in [
            "Nov 4th, 2026",
            "2026_11_04",
            "2026-11-04",
            "2026-11-4",
            "Foo",
        ] {
            assert_eq!(
                defaults.parse_written(text),
                defaults.parse_stem(text),
                "{text}"
            );
        }
    }

    #[derive(Debug, serde::Deserialize)]
    struct GoldenFixture {
        format: Vec<FormatVector>,
        parse: Vec<ParseVector>,
    }

    #[derive(Debug, serde::Deserialize)]
    struct FormatVector {
        fmt: String,
        date: GoldenDate,
        title: String,
    }

    #[derive(Debug, serde::Deserialize)]
    struct ParseVector {
        fmt: String,
        input: String,
        date: Option<GoldenDate>,
    }

    #[derive(Clone, Copy, Debug, serde::Deserialize)]
    struct GoldenDate {
        y: i32,
        m: u32,
        d: u32,
    }

    impl GoldenDate {
        fn into_journal_date(self) -> JournalDate {
            d(self.y, self.m, self.d)
        }
    }

    fn load_date_golden_fixture() -> GoldenFixture {
        serde_json::from_str(include_str!("../../../src/fixtures/date-golden.json"))
            .expect("parse src/fixtures/date-golden.json")
    }

    #[test]
    fn date_golden_fixture_matches_rust_format() {
        let fixture = load_date_golden_fixture();
        for vector in fixture.format {
            let got = Format::compile(&vector.fmt).format(vector.date.into_journal_date());
            assert_eq!(got, vector.title, "format {:?}", vector);
        }
    }

    #[test]
    fn date_golden_fixture_matches_rust_parse() {
        let fixture = load_date_golden_fixture();
        for vector in fixture.parse {
            let want = vector.date.map(GoldenDate::into_journal_date);
            let got = Format::compile(&vector.fmt).parse(&vector.input);
            assert_eq!(got, want, "parse {:?}", vector);
        }
    }

    /// Card g4czVA: a pattern part Tine does not support is reported in
    /// pattern order, tokenised as cljs-time `read-pattern` does.
    #[test]
    fn unsupported_pattern_parts_are_reported_in_order() {
        use UnsupportedHandling::{Literal, Quoted, ShorterFields};
        for (pattern, want) in [
            // Seen in Logseq issues #9542 and #9886.
            ("yyyy-MM-dd 'w'ww-E", vec![("'w'", Quoted), ("ww", Literal)]),
            ("yyyy-MM-dd-ww", vec![("ww", Literal)]),
            // FFF is illegal in cljs-time (#8570); dddd splits (#11429).
            ("EEE,FFF do MMM yyyy", vec![("FFF", Literal)]),
            ("yyyy/MM/dddd", vec![("dddd", ShorterFields)]),
            // cljs-time reads YYYY as the year and Do as the day ordinal.
            ("YYYY-MM-DD", vec![("YYYY", Literal), ("DD", Literal)]),
            ("MMMM Do, yyyy", vec![("D", Literal), ("o", Literal)]),
            // `o` is an ordinal only straight after a single `d` in Tine.
            ("ddo MMM", vec![("o", Literal)]),
            (
                "yyy MMMMM EEEEE",
                vec![
                    ("yyy", ShorterFields),
                    ("MMMMM", ShorterFields),
                    ("EEEEE", ShorterFields),
                ],
            ),
            (
                "h:mm a",
                vec![("h", Literal), ("mm", Literal), ("a", Literal)],
            ),
            ("''yyyy", vec![("''", Quoted)]),
            ("yyyy 'unterminated", vec![("'unterminated", Quoted)]),
        ] {
            let got: Vec<(String, UnsupportedHandling)> = unsupported_tokens(pattern)
                .into_iter()
                .map(|token| (token.text, token.handling))
                .collect();
            let want: Vec<(String, UnsupportedHandling)> = want
                .into_iter()
                .map(|(text, handling)| (text.to_string(), handling))
                .collect();
            assert_eq!(got, want, "{pattern}");
        }
    }

    /// Every default and OG preset pattern, and every pattern Tine's own tests
    /// round-trip, reports nothing.
    #[test]
    fn supported_patterns_report_nothing() {
        let og: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/og-journal-formats.json"
        ))
        .unwrap();
        let presets = og["formats"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["pattern"].as_str().unwrap());
        for pattern in presets.chain([
            DEFAULT_FILE_FORMAT,
            DEFAULT_TITLE_FORMAT,
            "yyyy-MM-dd",
            "dd-MM-yyyy",
            "yyyy.MM.dd",
            "EE E yyyy-MM-dd",
            "M/d/y",
            "yy-M-d",
            "EEEE, MMMM do, yyyy",
            "EEE do, MMM yyyy",
            "yyyy年MM月dd日",
            "",
        ]) {
            assert_eq!(unsupported_tokens(pattern), vec![], "{pattern:?}");
        }
    }

    /// Journal page identity (title, file stem, `is_canonical_stem`, parse) for
    /// the default and every OG preset is byte-identical to the capture made at
    /// bb0c6cccb, before detection existed.
    #[test]
    fn journal_identity_matches_pre_detection_capture() {
        let golden: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/journal-identity-golden.json"
        ))
        .unwrap();
        let rows = golden["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 689);
        for row in rows {
            let pattern = row["pattern"].as_str();
            let fmt = match row["role"].as_str().unwrap() {
                "title" => JournalFormat::new(None, pattern),
                _ => JournalFormat::new(pattern, None),
            };
            let date = JournalDate::from_ordinal(row["date"].as_i64().unwrap());
            let title = fmt.title(date);
            let stem = fmt.file_stem(date);
            let got = serde_json::json!({
                "pattern": pattern,
                "role": row["role"],
                "date": date.ordinal_key(),
                "title": title,
                "stem": stem,
                "canonical": fmt.is_canonical_stem(&stem),
                "parse_title": fmt.parse_stem(&title).map(|d| d.ordinal_key()),
                "parse_stem": fmt.parse_stem(&stem).map(|d| d.ordinal_key()),
            });
            assert_eq!(&got, row);
        }
    }

    #[test]
    fn i12_journal_title_fixture_matches_rust() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/i12-journal-title-golden.json"
        ))
        .unwrap();
        let fmt = JournalFormat::default();
        for case in fixture["cases"].as_array().unwrap() {
            let name = case["name"].as_str().unwrap();
            assert_eq!(
                fmt.parse_stem(name).is_some(),
                case["expected"].as_bool().unwrap(),
                "{name}"
            );
        }
    }

    /// The one date list includes the configured file-name
    /// format; every spelling it renders for a day parses back to that day,
    /// and the unknown-name link rule is that same parse.
    #[test]
    fn spellings_parse_back_and_the_file_name_format_counts() {
        let fmt = JournalFormat::new(Some("dd-MM-yyyy"), Some("EEEE, dd.MM.yyyy"));
        let day = d(2026, 10, 22);
        let spellings = fmt.spellings(day);
        for expected in ["22-10-2026", "Oct 22nd, 2026", "2026-10-22", "2026_10_22"] {
            assert!(
                spellings.iter().any(|s| s == expected),
                "{expected} in {spellings:?}"
            );
        }
        let mut unique = spellings.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), spellings.len(), "deduplicated: {spellings:?}");
        for spelling in &spellings {
            assert_eq!(fmt.parse_stem(spelling), Some(day), "{spelling}");
            assert!(fmt.absent_link_is_journal(spelling), "{spelling}");
        }
        assert!(!fmt.absent_link_is_journal("Launch"));
        // The prefilter never rejects a spelling the parser accepts, padded,
        // lenient or two-digit-year alike.
        let lenient = JournalFormat::new(Some("d.M.yy"), None);
        for (format, spelling, day) in [
            (&fmt, "October 22nd, 2026", d(2026, 10, 22)),
            (&fmt, "2026-10-22", d(2026, 10, 22)),
            (&lenient, "5.1.5", d(2005, 1, 5)),
            (&lenient, "05.01.05", d(2005, 1, 5)),
            (&fmt, "2010-10-10", d(2010, 10, 10)),
            (&lenient, "1.1.0", d(2000, 1, 1)),
        ] {
            assert_eq!(format.parse_stem(spelling), Some(day), "{spelling}");
            assert!(
                JournalFormat::day_spelling_prefilter(day)(spelling),
                "{spelling}"
            );
        }
        let may_spell = JournalFormat::day_spelling_prefilter(day);
        assert!(!may_spell("Oct 23rd, 2026"));
        assert!(!may_spell("Project 22"));
        assert!(!fmt.absent_link_is_journal("22-10"));
        // The writer's name is the configured one only; the ISO stem is
        // canonical (never a stray) but not the written name.
        assert!(fmt.writes_stem(day, "22-10-2026"));
        assert!(!fmt.writes_stem(day, "2026_10_22"));
        assert!(fmt.is_canonical_stem("2026_10_22"));
        assert!(fmt.is_canonical_stem("22-10-2026"));
        assert!(!fmt.is_canonical_stem("22-10-2026 copy"));
    }

    /// GH #863 D3: the stems a day's file may carry include every numeric
    /// width the parser accepts (default settings read `2026-11-1` as
    /// November 1), each parses back to that day, and the list is bounded.
    #[test]
    fn accepted_stems_cover_the_parsers_numeric_widths() {
        let fmt = JournalFormat::default();
        let day = d(2026, 11, 1);
        let stems = fmt.accepted_stems(day);
        for expected in [
            "2026_11_01",
            "2026_11_1",
            "2026-11-01",
            "2026-11-1",
            "Nov 1st, 2026",
            "Nov 01st, 2026",
        ] {
            assert!(
                stems.iter().any(|s| s == expected),
                "{expected} in {stems:?}"
            );
        }
        assert_eq!(stems[..3], fmt.spellings(day)[..], "spellings first");
        let mut unique = stems.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), stems.len(), "deduplicated: {stems:?}");
        for stem in &stems {
            assert_eq!(fmt.parse_stem(stem), Some(day), "{stem}");
        }
        assert_eq!(stems.len(), 6, "{stems:?}");
        // Bounded: one-digit month and day double each numeric pattern.
        assert_eq!(fmt.accepted_stems(d(2026, 1, 1)).len(), 10);
        assert_eq!(fmt.accepted_stems(d(2026, 11, 22)).len(), 3);
        // A two-digit year reads 2000 + digits: no other century is listed.
        let short = JournalFormat::new(Some("d.M.yy"), Some("d.M.yy"));
        let stems = short.accepted_stems(d(2005, 1, 5));
        assert!(stems.iter().any(|s| s == "5.1.5"), "{stems:?}");
        assert!(stems.iter().any(|s| s == "05.01.05"), "{stems:?}");
        assert!(short
            .accepted_stems(d(1999, 1, 5))
            .iter()
            .all(|s| !s.contains(".99")));
    }

    #[test]
    fn accepted_stems_stay_bounded_when_a_format_repeats_numeric_fields() {
        // Merge review r2 (GH #863): "yyyy-MM-dd" + " M" x 14 made 65,546 stems
        // for January 1 and ~196k stats under the writer, growing exponentially.
        let repeated = format!("yyyy-MM-dd{}", " M".repeat(14));
        let fmt = JournalFormat::new(Some(&repeated), Some("MMM do, yyyy"));
        let day = d(2026, 1, 1);
        let stems = fmt.accepted_stems(day);
        let bound = fmt.spellings(day).len() + 2 * 16; // two patterns, WIDTH_RENDERINGS_MAX each
        assert!(stems.len() <= bound, "{} stems", stems.len());
        // The pattern's ordinary spelling is still tried.
        assert!(
            stems.iter().any(|s| s.starts_with("2026-01-01 1 1")),
            "{stems:?}"
        );
    }
}
