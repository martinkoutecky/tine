//! Scheduled and deadline, and beside them when a task was closed, each a line of its own; it is a property with a name and a value like any other.
use crate::meaning::own;
use crate::{Day, Patch, Property, PropertyName};
use lsdoc::ast;
use serde::{Deserialize, Serialize};
use std::ops::Range;
use ts_rs::TS;

/// Which of the two dates of a block: when one means to work on it, or when it must be done.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
pub enum DateKind {
    Scheduled,
    Deadline,
}

impl DateKind {
    pub fn name(self) -> &'static str {
        match self {
            DateKind::Scheduled => "scheduled",
            DateKind::Deadline => "deadline",
        }
    }
    pub fn as_property(self) -> PropertyName {
        match self {
            DateKind::Scheduled => PropertyName::SCHEDULED,
            DateKind::Deadline => PropertyName::DEADLINE,
        }
    }
    pub fn of(name: &PropertyName) -> Option<Self> {
        [DateKind::Scheduled, DateKind::Deadline].into_iter().find(|k| k.as_property() == *name)
    }
}

/// `<2026-07-07 Tue 14:30 +1w>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct When {
    pub day: Day,
    pub time: Option<Time>,
    pub repeat: Option<Repeat>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Time {
    pub hour: u8,
    pub minute: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Repeat {
    pub from: CountedFrom,
    pub every: u32,
    pub unit: Unit,
}

/// What the next time is counted from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum CountedFrom {
    /// `+`: the planned date.
    Planned,
    /// `++`: the same, past all missed times.
    NextToCome,
    /// `.+`: the day of finishing.
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Unit {
    Hour,
    Day,
    Week,
    Month,
    Year,
}

const FROM: [(CountedFrom, &str); 3] =
    [(CountedFrom::NextToCome, "++"), (CountedFrom::Finished, ".+"), (CountedFrom::Planned, "+")];
const UNITS: [(Unit, char); 5] =
    [(Unit::Hour, 'h'), (Unit::Day, 'd'), (Unit::Week, 'w'), (Unit::Month, 'm'), (Unit::Year, 'y')];

impl When {
    pub fn as_said(&self) -> String {
        let mut text = self.day.as_said("<yyyy-MM-dd E");
        let more = [self.time.map(Time::as_said), self.repeat.map(Repeat::as_said)];
        for word in more.into_iter().flatten() {
            text.push(' ');
            text.push_str(&word);
        }
        text + ">"
    }

    /// As somebody writes it who sets a date by a command: `2026-12-10`, `2026-12-10 14:00 +1w`, with or without the
    /// brackets and the weekday. `None`: not all of it is understood.
    pub fn typed(text: &str) -> Option<Self> {
        let inside = text.trim().trim_start_matches('<').trim_end_matches('>');
        let is_known = |word: &str| {
            Time::read(word).is_some() || Repeat::read(word).is_some() || word.chars().all(char::is_alphabetic)
        };
        Self::read(&format!("<{inside}>")).filter(|_| inside.split_whitespace().skip(1).all(is_known))
    }

    /// What is no weekday, time or repetition in it is left out; `None`: no calendar has the day.
    pub(crate) fn read(stamp: &str) -> Option<Self> {
        let inside = stamp.trim().strip_prefix('<')?.strip_suffix('>')?;
        let mut parts = inside.split_whitespace();
        let mut date = parts.next()?.splitn(3, '-').map(|n| n.parse::<u16>().ok());
        let mut part = || date.next().flatten();
        let day = Day::new(part()?, u8::try_from(part()?).ok()?, u8::try_from(part()?).ok()?)?;
        let rest: Vec<_> = parts.collect();
        Some(When {
            day,
            time: rest.iter().find_map(|p| Time::read(p)),
            repeat: rest.iter().find_map(|p| Repeat::read(p)),
        })
    }
}

/// Whether this is a date in its brackets and nothing else: no word of the user's stands in it but one that may be a weekday.
pub(crate) fn is_stamp_alone(text: &str) -> bool {
    let Some(inside) = text.trim().strip_prefix('<').and_then(|text| text.strip_suffix('>')) else { return false };
    let is_sign = |word: &&str| word.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c));
    let mut rest = inside.split_whitespace().skip(1).filter(|word| !is_sign(word));
    let is_weekday = rest.next().is_none_or(|word| word.chars().all(char::is_alphabetic)) && rest.next().is_none();
    is_weekday && !inside.contains(['<', '>']) && When::read(text).is_some()
}

/// What makes the stamp `old`, which begins at `from`, say this date: only the words that say something else are written
/// anew. So what is not understood stays, such as a warning (`-3d`), and not many letters are new however long it is.
pub(crate) fn redated(old: &str, from: usize, when: &When) -> Vec<Patch> {
    let whole = || vec![Patch { part: from..from + old.len(), text: when.as_said() }];
    let Some(was) = When::read(old) else { return whole() };
    let mut words: Vec<(Range<usize>, &str)> = vec![];
    let mut at = 1; // behind the `<`
    for word in old[1..old.len() - 1].split(char::is_whitespace) {
        words.push((at..at + word.len(), word));
        at += word.len() + 1;
    }
    let mut patches = vec![];
    let mut puts = |part: Range<usize>, text: String| {
        patches.push(Patch { part: from + part.start..from + part.end, text });
    };
    let weekday = words.get(1).filter(|(_, word)| !word.is_empty() && word.chars().all(char::is_alphabetic));
    if was.day != when.day {
        puts(words[0].0.clone(), when.day.as_said("yyyy-MM-dd"));
        if let Some((part, _)) = weekday {
            puts(part.clone(), when.day.as_said("E"));
        }
    }
    let mut behind = weekday.unwrap_or(&words[0]).0.end; // where a new word goes
    let time = words.iter().find(|(_, word)| Time::read(word).is_some());
    match (time, was.time, when.time) {
        (Some((part, word)), Some(from), Some(to)) if from != to => {
            let (first, end) = word.split_once('-').map_or((*word, None), |(first, end)| (first, Some(end)));
            puts(part.start..part.start + first.len(), to.as_said());
            // the end of a span of time (`14:00-15:00`) moves with its beginning
            if let Some((end, time)) = end.and_then(|end| Some((end, Time::read(end)?))) {
                let said = time.moved(to.minutes() - from.minutes()).as_said();
                puts(part.end - end.len()..part.end, said);
            }
        }
        (Some((part, _)), _, None) => puts(part.start - 1..part.end, String::new()),
        (None, _, Some(time)) => puts(behind..behind, format!(" {}", time.as_said())),
        _ => {}
    }
    behind = time.map_or(behind, |(part, _)| part.end);
    let repeat = words.iter().find(|(_, word)| Repeat::read(word).is_some());
    match (repeat, when.repeat) {
        (Some((part, _)), Some(repeat)) if was.repeat != when.repeat => puts(part.clone(), repeat.as_said()),
        (Some((part, _)), None) => puts(part.start - 1..part.end, String::new()),
        (None, Some(repeat)) => puts(behind..behind, format!(" {}", repeat.as_said())),
        _ => {}
    }
    patches.sort_by_key(|patch| patch.part.start);
    patches
}

impl Time {
    fn as_said(self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }
    fn minutes(self) -> i32 {
        i32::from(self.hour) * 60 + i32::from(self.minute)
    }
    /// So many minutes later, round the clock.
    fn moved(self, minutes: i32) -> Self {
        let all = (self.minutes() + minutes).rem_euclid(24 * 60);
        Time { hour: (all / 60) as u8, minute: (all % 60) as u8 }
    }
    fn read(text: &str) -> Option<Self> {
        let (hour, minute) = text.split_once(':')?;
        let (hour, minute) = (hour.parse().ok()?, minute.get(..2)?.parse().ok()?);
        (hour < 24 && minute < 60).then_some(Time { hour, minute })
    }
}

impl Repeat {
    fn as_said(self) -> String {
        let from = FROM.iter().find(|(f, _)| *f == self.from).map_or("", |(_, sign)| sign);
        let unit = UNITS.iter().find(|(u, _)| *u == self.unit).map_or('d', |(_, letter)| *letter);
        format!("{from}{}{unit}", self.every)
    }
    /// Of `+1w/2w`, which Org has for habits, the first counts.
    fn read(text: &str) -> Option<Self> {
        let text = text.split_once('/').map_or(text, |(first, _)| first);
        let (from, rest) = FROM.iter().find_map(|(from, sign)| Some((*from, text.strip_prefix(sign)?)))?;
        let unit = UNITS.iter().find(|(_, letter)| rest.ends_with(*letter))?.0;
        let count = &rest[..rest.len() - 1];
        let is_number = !count.is_empty() && count.bytes().all(|b| b.is_ascii_digit());
        // of more steps than fit no day comes either
        let every = count.parse().ok().or(is_number.then_some(u32::MAX)).filter(|n| *n > 0)?;
        Some(Repeat { from, every, unit })
    }
}

/// The dates that stand where they count: below the first line, at the beginning of a line or behind another one there.
pub(crate) fn dates(text: &str, inlines: &[ast::Inline]) -> Vec<Property> {
    let mut found = Vec::new();
    let mut end = 0; // of the last one
    for inline in inlines {
        let ast::Inline::Timestamp { ts, planning: Some(planning), .. } = inline else { continue };
        let (keyword, stamp) = (own(planning.keyword), own(planning.timestamp));
        let from = text[..keyword.start].rfind('\n').map_or(0, |n| n + 1);
        if from == 0 || !text[from.max(end)..keyword.start].trim().is_empty() {
            continue;
        }
        end = stamp.end;
        let name = PropertyName::of(ts);
        if DateKind::of(&name).is_some() || name == PropertyName::CLOSED {
            let to = text[stamp.end..].find('\n').map_or(text.len(), |n| stamp.end + n);
            found.push(Property::new(ts.to_lowercase(), text[stamp].to_owned(), from..to));
        }
    }
    found
}

impl Property {
    /// If it is a date: which one, and when; `None` also if no calendar has it.
    pub fn as_date(&self) -> Option<(DateKind, When)> {
        Some((DateKind::of(&self.name)?, When::read(&self.value)?))
    }

    /// Of a date: `+1w`, `.+1w`, `++1w` stands in it.
    pub fn repeats(&self) -> bool {
        self.value.split([' ', '>']).any(|word| Repeat::read(word).is_some())
    }

    /// Of a date: `SCHEDULED: <…>` without what else stands in its line; its stamp alone.
    pub fn parts_of_date(&self, text: &str) -> Option<(Range<usize>, Range<usize>)> {
        let line = text.get(self.line.clone())?;
        let word = line.to_ascii_lowercase().find(&format!("{}:", self.spelled))?;
        let stamp = word + line[word..].find(&self.value)?;
        let from = self.line.start;
        Some((from + word..from + stamp + self.value.len(), from + stamp..from + stamp + self.value.len()))
    }
}
