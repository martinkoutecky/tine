//! Changes of what stands in a block's text by a rule: state, properties, time record.
use crate::dates::{is_stamp_alone, redated};
use crate::every::every;
use crate::file_form::first_part;
use crate::head::end_of_front;
use crate::lines::{is_in_quote, together};
use crate::meaning::whole_lines;
use crate::own_lines::{own_in_file, way_back};
use crate::{DateKind, Kind, Meaning, Moment, Property, PropertyName, State, When, meaning, queries};
use rules::Block;
use serde::{Deserialize, Serialize};
use std::ops::Range;
use ts_rs::TS;

/// This part of the block's text is to be this instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Patch {
    pub part: Range<usize>,
    pub text: String,
}

/// `[#A]`, `[#B]`, `[#C]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Priority {
    A,
    B,
    C,
}

impl Priority {
    pub const ALL: &'static [Priority] = every!(Priority: A, B, C);

    pub fn word(self) -> &'static str {
        match self {
            Priority::A => "A",
            Priority::B => "B",
            Priority::C => "C",
        }
    }
    fn as_said(self) -> String {
        format!("[#{}]", self.word())
    }
    pub fn of_word(word: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|p| p.word() == word)
    }
    /// Of `[#A]`.
    pub fn of(text: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|p| p.as_said() == text)
    }
}

/// Makes the block a task in this state, or none. `None`: it is so already.
pub fn set_state(block: &Block, kind: Kind, state: Option<State>) -> Option<Patch> {
    let (said, text) = (meaning(block, kind), block.text());
    let word = state.map_or("", State::word);
    match said.state {
        Some((now, _)) if Some(now) == state => None,
        Some((_, part)) if state.is_some() => Some(Patch { part, text: word.to_owned() }),
        Some((_, part)) => {
            let blank = text[part.end..].starts_with(' ');
            Some(Patch { part: part.start..part.end + usize::from(blank), text: String::new() })
        }
        None if state.is_none() => None,
        None => {
            let end = if said.priority.is_none() && said.begins_with_line() { " \n" } else { " " };
            let at = said.priority.as_ref().map_or(said.words_from(text), |p| p.start);
            Some(before_words(text, at, word, end))
        }
    }
}

/// A sign where the words begin. What stands before it, a state or the signs of a heading, may have no blank behind it.
fn before_words(text: &str, at: usize, sign: &str, end: &str) -> Patch {
    let is_behind_word = at > 0 && !text[..at].ends_with([' ', '\n']);
    let text = if is_behind_word { format!(" {sign}") } else { format!("{sign}{end}") };
    Patch { part: at..at, text }
}

/// Gives the block a priority, or takes it away. `None`: it is so already.
pub fn set_priority(block: &Block, kind: Kind, priority: Option<Priority>) -> Option<Patch> {
    let said = meaning(block, kind);
    let text = block.text();
    let new = priority.map_or(String::new(), Priority::as_said);
    match (said.priority.clone(), priority) {
        (Some(part), Some(_)) if text[part.clone()] == new => None,
        (Some(part), Some(_)) => Some(Patch { part, text: new }),
        (Some(part), None) => {
            let blank = text[part.end..].starts_with(' ');
            Some(Patch { part: part.start..part.end + usize::from(blank), text: String::new() })
        }
        (None, None) => None,
        (None, Some(_)) => {
            let at = said.words_from(text);
            let end = if said.begins_with_line() { " \n" } else { " " };
            Some(before_words(text, at, &new, end))
        }
    }
}

/// Sets one of the two dates or takes it away; what else stands in its line stays. A new one goes below the first line, the
/// deadline behind the scheduled. None: it is so already.
pub fn set_date(block: &Block, kind: Kind, which: DateKind, when: Option<&When>) -> Vec<Patch> {
    let said = meaning(block, kind);
    let text = block.text();
    let old = said.dates.iter().find(|d| d.name == which.as_property());
    match (old, when) {
        (None, None) => vec![],
        (Some(old), Some(when)) => {
            let Some((_, stamp)) = old.parts_of_date(text) else { return vec![] };
            redated(&text[stamp.clone()], stamp.start, when)
        }
        (Some(old), None) => {
            let Some((part, _)) = old.parts_of_date(text) else { return vec![] };
            let is_alone =
                text[old.line.start..part.start].trim().is_empty() && text[part.end..old.line.end].trim().is_empty();
            let blank = usize::from(text[part.end..].starts_with(' '));
            let part = if is_alone { with_line_end(text, &old.line) } else { part.start..part.end + blank };
            vec![Patch { part, text: String::new() }]
        }
        (None, Some(when)) => {
            let line = format!("{}: {}", which.name().to_uppercase(), when.as_said());
            let first = text.find('\n').unwrap_or(text.len());
            // a first line that is nothing but the date is only text (06): the date goes where it counts
            let name = format!("{}: ", which.name().to_uppercase());
            let is_date_alone = text[..first].trim_start().strip_prefix(&name).is_some_and(is_stamp_alone);
            let in_its_place = Patch { part: 0..first, text: format!("\n{line}") };
            if is_date_alone && is_read(block, kind, &in_its_place, &line) {
                return vec![in_its_place];
            }
            let what = if which == DateKind::Scheduled { OwnLine::Scheduled } else { OwnLine::Date };
            room_for(block, kind, what).map(|room| room.with(&line)).into_iter().collect()
        }
    }
}

/// Sets a property of a block, or of the page if it is the head, or takes it away, in every line that names it (05). None: it
/// is so already.
pub fn set_property(block: &Block, kind: Kind, name: &PropertyName, value: Option<&str>) -> Vec<Patch> {
    let said = meaning(block, kind);
    let text = block.text();
    let is_it = |p: &&Property| p.name == *name;
    let old = || said.properties.iter().filter(is_it);
    match value {
        Some(value) if old().next().is_none() => {
            if let Some(part) = spelled_with_blanks(text, kind, &said, name) {
                return vec![Patch { part, text: property_line(kind, name, value) }];
            }
            let of_block = || {
                let what = if kind == Kind::Org { OwnLine::InDrawer } else { OwnLine::Property };
                room_for(block, kind, what).map(|room| room.with(&property_line(kind, name, value)))
            };
            let of_page = if block.is_head() { said_of_page(block, kind, &said, name, value) } else { None };
            let mut new = of_page.or_else(of_block);
            if let Some(patch) = new.as_mut().filter(|_| block.is_head() && text.is_empty()) {
                patch.text = patch.text.trim_start().to_owned();
            }
            new.into_iter().collect()
        }
        Some(value) => old().filter(|p| p.value != value).map(|p| revalued(text, p, value)).collect(),
        None => {
            // a date counts only below the first line: if it would become that, an empty one stays
            let is_date_next =
                |part: &Range<usize>| part.start == 0 && said.dates.iter().any(|d| d.line.start == part.end);
            let part = |part: Range<usize>| if is_date_next(&part) { 0..part.end - 1 } else { part };
            let whole = taken(text, &said, |p| is_it(&p)).into_iter().map(part);
            // an `id::` ends the quote above it, for what stands below: without it a blank line has to
            let ended_quote = |part: &Range<usize>| {
                *name == PropertyName::ID && part.end < text.len() && is_in_quote(&text[..part.start])
            };
            whole.map(|part| Patch { text: if ended_quote(&part) { "\n" } else { "" }.to_owned(), part }).collect()
        }
    }
}

/// `Due Date:: x`, of which the user says that it is this property. In Markdown it is text for Logseq, and so for us
/// (questions/Q-BLANK-IN-A-NAME.md); set, it is written so that both read it.
fn spelled_with_blanks(text: &str, kind: Kind, said: &Meaning, name: &PropertyName) -> Option<Range<usize>> {
    let mut at = 0;
    let mut lines = text.split_inclusive('\n').map(|line| {
        at += line.len();
        at - line.len()..at - line.len() + line.trim_end().len()
    });
    let is_it = |line: &Range<usize>| {
        let words = text[line.clone()].split_once("::").filter(|(_, value)| value.is_empty() || value.starts_with(' '));
        words.is_some_and(|(key, _)| key.trim().contains(' ') && PropertyName::of(key.trim()) == *name)
            && !said.code.iter().any(|code| code.lines.contains(&line.start))
    };
    if kind == Kind::Markdown { lines.find(is_it) } else { None }
}

/// Each line gets the value that `to` gives it, or goes if that is empty; `None`: it stays as it is.
pub fn set_lines(block: &Block, kind: Kind, to: impl Fn(&Property) -> Option<String>) -> Vec<Patch> {
    let (text, said) = (block.text(), meaning(block, kind));
    let goes = |p: &Property| to(p).is_some_and(|value| value.is_empty());
    let revalued = |p: &Property| Some(revalued(text, p, &to(p).filter(|value| !value.is_empty())?));
    let gone = taken(text, &said, goes).into_iter().map(|part| Patch { part, text: String::new() });
    let mut found: Vec<Patch> = said.properties.iter().filter_map(revalued).chain(gone).collect();
    found.sort_by_key(|p| p.part.start);
    found
}

/// The whole lines of these, with the signs round them if nothing else is left between.
fn taken(text: &str, said: &Meaning, goes: impl Fn(&Property) -> bool) -> Vec<Range<usize>> {
    let mut lines: Vec<_> = said.properties.iter().filter(|p| goes(p)).map(|p| p.line.clone()).collect();
    for drawer in &said.drawers {
        let inside = || said.properties.iter().filter(|p| drawer.lines.contains(&p.line.start));
        if inside().next().is_some() && inside().all(&goes) {
            lines.push(drawer.lines.clone());
        }
    }
    whole_lines(text, lines)
}

/// The name stays as it is spelled.
fn revalued(text: &str, old: &Property, value: &str) -> Patch {
    let line = &text[old.line.clone()];
    let before = line.trim_end().strip_suffix(old.value.trim()).unwrap_or(line).trim_end();
    Patch { part: old.line.start + before.len()..old.line.end, text: format!(" {value}") }
}

/// The same of a page that says such things otherwise than a block does: among the lines between `---`, in Org as
/// `#+name: value`, unless the page has a drawer (chapter 13). `None`: it says them as a block.
fn said_of_page(head: &Block, kind: Kind, said: &Meaning, name: &PropertyName, value: &str) -> Option<Patch> {
    let text = head.text();
    let under = |last: &Property, line: String| {
        let end = last.line.end;
        Patch { part: end..end, text: format!("\n{line}") }
    };
    match kind {
        Kind::Markdown => {
            let front = said.front_matter(text)?;
            let last = said.properties.iter().rfind(|p| p.line.end < front.end)?;
            Some(under(last, format!("{}: {value}", name.as_page())))
        }
        Kind::Org if said.has_drawer(text) => None,
        Kind::Org => {
            let line = line_of_page(name.as_page(), value, kind);
            let at = said.end_of_top(text);
            Some(if at == 0 {
                Patch { part: 0..0, text: line + "\n" }
            } else {
                Patch { part: at..at, text: format!("\n{line}") }
            })
        }
    }
}

/// The line by which a head says this.
pub(crate) fn line_of_page(name: &str, value: &str, kind: Kind) -> String {
    match kind {
        Kind::Markdown => format!("{name}:: {value}"),
        Kind::Org => format!("#+{name}: {value}"),
    }
}

/// Org: a `:` in the drawer of the properties, which is made if there is none, for a name to be written behind; and the
/// place behind it.
pub fn drawer_line(block: &Block) -> (Patch, usize) {
    let new = room(block.text(), &meaning(block, Kind::Org), Kind::Org, OwnLine::InDrawer).with(":");
    let at = new.part.start + new.text.find("\n:\n").map_or(new.text.len(), |n| n + 2);
    (new, at)
}

pub(crate) fn property_line(kind: Kind, name: &PropertyName, value: &str) -> String {
    match kind {
        Kind::Markdown => format!("{}:: {value}", name.as_page()),
        Kind::Org => format!(":{}: {value}", name.as_page()),
    }
}

/// A line that belongs to a block and not to its words, by the place it needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnLine {
    Scheduled,
    /// Any other date.
    Date,
    /// `name:: value`.
    Property,
    /// `:name: value`, which is a property only between `:PROPERTIES:` and `:END:`.
    InDrawer,
    /// The whole of it.
    Record,
}

impl Property {
    /// How this line of the text is carried to another block.
    pub fn own_line(&self, text: &str) -> OwnLine {
        let is_date = [PropertyName::SCHEDULED, PropertyName::DEADLINE, PropertyName::CLOSED].contains(&self.name)
            && self.parts_of_date(text).is_some();
        match is_date {
            true if self.name == PropertyName::SCHEDULED => OwnLine::Scheduled,
            true => OwnLine::Date,
            false if text[self.line.clone()].trim_start().starts_with(':') => OwnLine::InDrawer,
            false => OwnLine::Property,
        }
    }
}

/// The place in a text for such lines, one or several of a kind under each other, with what must stand around them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    pub at: usize,
    pub before: &'static str,
    pub after: &'static str,
}

impl Room {
    pub fn with(&self, lines: &str) -> Patch {
        Patch { part: self.at..self.at, text: [self.before, lines, self.after].concat() }
    }
}

/// Where a line of this kind is put so that it is read as one and all others still are: whoever gives a block a property, a
/// date or a record, or carries one there from another block, asks this. `None`: the block has no such place.
pub fn room_for(block: &Block, kind: Kind, what: OwnLine) -> Option<Room> {
    let sample = match what {
        OwnLine::Scheduled => "SCHEDULED: <2026-07-07 Tue>",
        OwnLine::Date => "DEADLINE: <2026-07-07 Tue>",
        OwnLine::Property => "x:: 1",
        OwnLine::InDrawer => ":x: 1",
        OwnLine::Record => ":LOGBOOK:\n:END:",
    };
    way_back(block, kind, what, sample)
}

/// Below the others of its kind, or else above the words; the best first.
pub(crate) fn rooms(block: &Block, kind: Kind, what: OwnLine) -> impl Iterator<Item = Room> {
    let text = block.text();
    let said = meaning(block, kind);
    // below the first line it might lie in a code block, a quote or the like
    let marks = said.state.as_ref().map(|s| s.1.end).max(said.priority.as_ref().map(|p| p.end));
    // without the blank behind it a state would be a word
    let marks = marks.map_or(0, |end| end + usize::from(text[end..].starts_with(' ')));
    let above = Room::of(what, marks, true, kind);
    let below = match what {
        OwnLine::Property if block.is_head() => {
            let at = said.end_of_top(text);
            Room::of(what, at, is_at_start(text, at), kind)
        }
        _ => room(text, &said, kind, what),
    };
    // or part the lines of a table, which would be read, but no longer as a table
    // or the lines of another program between two lines `---`, wherever the head of his page has gone
    let between = Some(kind).filter(|k| *k == Kind::Markdown).and_then(|_| end_of_front(text)).map(|end| 0..end);
    let mut whole = together(block, kind).into_iter().chain(between);
    let parted = whole.find(|part| part.start < below.at && below.at < part.end);
    let behind = parted.as_ref().map(|part| Room::of(what, text[..part.end].trim_end().len(), false, kind));
    // in Org nothing of its own can stand before the first line but behind an empty one
    // and between a state and what begins on its line, a query over several, it would leave the state alone on that line
    let is_beside_marks = marks > 0 && parted.as_ref().is_some_and(|part| part.start == 0);
    let [first, second] =
        if kind == Kind::Org || is_beside_marks { [behind, Some(above)] } else { [Some(above), behind] };
    let last = behind_quote(text, below);
    [parted.is_none().then_some(below), first, second, Some(below), last].into_iter().flatten()
}

/// Behind the quote that takes in what is put here, and a blank line: the last resort, as before the words of a heading
/// nothing can stand.
fn behind_quote(text: &str, room: Room) -> Option<Room> {
    let before = if room.before == "\n" { "\n\n" } else { "\n\n:PROPERTIES:\n" };
    let behind = &text[room.at..];
    let at = room.at + behind.find("\n\n").unwrap_or(behind.trim_end().len());
    (room.at > 0 && room.before.starts_with('\n')).then_some(Room { at, before, after: room.after })
}

impl Room {
    /// `is_above`: the text goes on behind it. A date counts only below the first line, and in Org nothing else does either; a
    /// drawer would be lost with the first letter typed before it.
    fn of(what: OwnLine, at: usize, is_above: bool, kind: Kind) -> Self {
        let is_date = matches!(what, OwnLine::Scheduled | OwnLine::Date);
        let is_first = is_above && at == 0 && kind == Kind::Markdown && !is_date && what != OwnLine::InDrawer;
        let (before, after) = match (what, is_first) {
            (OwnLine::InDrawer, _) => ("\n:PROPERTIES:\n", "\n:END:"),
            (_, true) => ("", ""),
            (_, false) => ("\n", ""),
        };
        let after = match (after, is_above) {
            (after, false) => after,
            ("", true) => "\n",
            (_, true) => "\n:END:\n",
        };
        Room { at, before, after }
    }
}

fn room(text: &str, said: &Meaning, kind: Kind, what: OwnLine) -> Room {
    if what == OwnLine::InDrawer {
        let last = said.properties.iter().rfind(|p| p.own_line(text) == what).map(|p| p.line.end);
        let begun = || said.drawers.iter().find_map(|d| d.opens()).map(|open| open.end);
        if let Some(at) = last.or_else(begun) {
            return Room { at, before: "\n", after: "" };
        }
    }
    let first = text.find('\n').unwrap_or(text.len());
    let at = match what {
        OwnLine::Scheduled => {
            let before_all = said.dates.iter().map(|d| d.line.start).min();
            before_all.filter(|at| *at > first).map_or(first, |at| at - 1)
        }
        OwnLine::Date => said.dates.last().map_or(first, |d| d.line.end),
        OwnLine::Property | OwnLine::InDrawer | OwnLine::Record => said.end_of_own(text),
    };
    Room::of(what, at, is_at_start(text, at), kind)
}

fn is_at_start(text: &str, at: usize) -> bool {
    at == 0 && !text.is_empty() && !text.starts_with('\n')
}

/// With this in the text the lines in it are the block's own in its file, all the others still are, and its words say the same.
pub(crate) fn is_read(old: &Block, kind: Kind, patch: &Patch, lines: &str) -> bool {
    let mut text = old.text().to_owned();
    text.replace_range(patch.part.clone(), &patch.text);
    let new = old.saying(text);
    let at = patch.part.start + patch.text.find(lines).unwrap_or_default();
    let end = at + lines.len();
    let own = own_in_file(&new, kind);
    // without the line ends: a date may come between two properties
    let count = |text: &str| text.lines().map(str::len).sum::<usize>();
    let all = |block: &Block, own: &[(OwnLine, Range<usize>)]| {
        own.iter().map(|(_, l)| count(&block.text()[l.clone()])).sum::<usize>()
    };
    let is_torn =
        || !old.is_head() && first_part(&new, kind).is_some_and(|first| first < end || first_part(old, kind).is_none());
    let says = |block: &Block| {
        let said = meaning(block, kind);
        let asked: Vec<String> = queries(block, kind).into_iter().map(|query| query.text).collect();
        (said.state.map(|s| s.0), said.priority.is_some(), asked)
    };
    own.iter().any(|(_, l)| l.start <= at && end <= l.end)
        && all(&new, &own) >= all(old, &own_in_file(old, kind)) + count(lines)
        && !is_torn()
        && says(old) == says(&new)
}

fn with_line_end(text: &str, part: &Range<usize>) -> Range<usize> {
    if part.start > 0 { part.start - 1..part.end } else { 0..(part.end + 1).min(text.len()) }
}

/// Begins a span of the time record. `None`: the block has no place for one.
pub fn start_clock(block: &Block, kind: Kind, now: Moment, seconds: bool) -> Option<Patch> {
    record_line(block, kind, &format!("CLOCK: [{}]", now.as_said(seconds)))
}

/// A line more in the time record, first in it as the newest.
pub(crate) fn record_line(block: &Block, kind: Kind, line: &str) -> Option<Patch> {
    let text = block.text();
    match meaning(block, kind).records.last() {
        Some(record) => {
            let first = text[record.clone()].find('\n').map_or(record.end, |n| record.start + n);
            Some(Patch { part: first..first, text: format!("\n{line}") })
        }
        None => Some(room_for(block, kind, OwnLine::Record)?.with(&format!(":LOGBOOK:\n{line}\n:END:"))),
    }
}

/// Ends the span that runs. `None`: none does.
pub fn stop_clock(block: &Block, kind: Kind, now: Moment, seconds: bool) -> Option<Patch> {
    let mut said = meaning(block, kind); // the state may say by now that none runs
    let running = crate::record::open_last(&mut said.clocks)?;
    let at = running.line.end;
    Some(Patch { part: at..at, text: crate::record::ended(running.from, now, seconds) })
}
