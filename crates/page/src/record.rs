//! The time record of a task: the spans in which it was worked on.
use crate::{Day, Kind, Moment, Patch, meaning};
use rules::Block;
use serde::{Deserialize, Serialize};
use std::ops::Range;
use ts_rs::TS;

/// From when to when somebody worked on it, as the line says.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct Span {
    pub from: Moment,
    pub to: Option<Moment>,
}

/// A span of the time record. One without an end runs only if it is the latest of a task that is being worked on: others were
/// left open by another program, and nobody knows how long they lasted (Q58).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clock {
    pub from: Moment,
    pub to: Option<Moment>,
    pub runs: bool,
    pub line: Range<usize>,
}

/// A span as it is shown.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct Worked {
    pub from: Moment,
    pub to: Option<Moment>,
    pub runs: bool,
}

impl Clock {
    pub fn span(&self) -> Span {
        Span { from: self.from, to: self.to }
    }
    pub fn worked(&self) -> Worked {
        Worked { from: self.from, to: self.to, runs: self.runs }
    }
    /// For so many seconds until now; one that was left open doesn't count.
    pub fn seconds(&self, now: Moment) -> i64 {
        let to = self.to.unwrap_or(if self.runs { now } else { self.from });
        (to.seconds() - self.from.seconds()).max(0)
    }
}

/// Of those without an end the one that runs, if any does.
pub(crate) fn open_last(clocks: &mut [Clock]) -> Option<&mut Clock> {
    clocks.iter_mut().filter(|c| c.to.is_none()).reduce(|a, b| if b.from.seconds() > a.from.seconds() { b } else { a })
}

/// A span that says `old`, with `before` others above it that say the same, gets other times, and what it lasted follows; one
/// that runs goes on running. The line keeps its form, with seconds or without. `None`: there is no such span.
pub fn correct_clock(block: &Block, kind: Kind, before: usize, old: &Span, new: &Span) -> Option<Patch> {
    let said = meaning(block, kind);
    let clock = said.clocks.iter().filter(|c| c.span() == *old).nth(before)?;
    let line = &block.text()[clock.line.clone()];
    let start = line.find("CLOCK: ")?;
    let seconds = line[start..].split(']').next()?.matches(':').count() > 2;
    let mut text = format!("CLOCK: [{}]", new.from.as_said(seconds));
    let mut end = start + line[start..].find(']')? + 1;
    if let Some(to) = new.to.filter(|_| !clock.runs) {
        let to = to.max(new.from);
        text.push_str(&ended(new.from, to, seconds));
        if old.to.is_some() {
            end += line[end..].find(']')? + 1;
        }
        // and what is said to have passed between them, but nothing that stands behind
        if let Some(rest) = line[end..].trim_start().strip_prefix("=>") {
            end = line.len() - rest.trim_start().trim_start_matches(|c: char| c.is_ascii_digit() || c == ':').len();
        }
    }
    let at = clock.line.start;
    Some(Patch { part: at + start..at + end, text })
}

/// What stands behind the start of a span that is over.
pub(crate) fn ended(from: Moment, to: Moment, seconds: bool) -> String {
    let took = (to.seconds() - from.seconds()).max(0);
    let mut lasted = format!("{:02}:{:02}", took / 3600, took / 60 % 60);
    if seconds {
        lasted.push_str(&format!(":{:02}", took % 60));
    }
    format!("--[{}] =>  {lasted}", to.as_said(seconds))
}

/// The spans in the lines of a record.
pub(crate) fn clocks(text: &str, record: Range<usize>) -> Vec<Clock> {
    let mut at = record.start;
    let mut clocks = Vec::new();
    for line in text[record].split_inclusive('\n') {
        let range = at..at + line.trim_end().len();
        at += line.len();
        let Some(times) = line.trim().strip_prefix("CLOCK: ") else { continue };
        let (from, to) = times.split_once("--").map_or((times, None), |(from, to)| (from, Some(stamp(to))));
        // one whose end can't be read does not run: nobody writes another end behind it
        if let (Some(from), None | Some(Some(_))) = (stamp(from), to) {
            clocks.push(Clock { from, to: to.flatten(), runs: false, line: range });
        }
    }
    clocks
}

/// `[2026-07-07 Tue 14:30:05]`, the seconds perhaps missing, and what may stand behind it.
fn stamp(text: &str) -> Option<Moment> {
    let inside = text.trim_start().strip_prefix('[')?.split_once(']')?.0;
    let mut parts = inside.split(' ').filter(|p| !p.is_empty());
    let mut date = parts.next()?.splitn(3, '-').map(|n| n.parse::<u16>().ok());
    let mut time = parts.next_back()?.split(':').map(|n| n.parse::<u8>().ok());
    let day = Day { year: date.next()??, month: date.next()?? as u8, day: date.next()?? as u8 };
    Some(Moment { day, hour: time.next()??, minute: time.next()??, second: time.next().flatten().unwrap_or(0) })
}
