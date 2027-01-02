//! What stands at a reference to a block instead of its id (chapter 04): the first line of its words.
use crate::meaning::{whole_lines, without_signs};
use crate::{Kind, Macros, Mark, MarkKind, Meaning, Reading, Slot, SlotKind, meaning, paint_with, slots};
use rules::Block;
use serde::{Deserialize, Serialize};
use std::ops::Range;
use ts_rs::TS;

/// As the window gets it, with the places of `text` as JavaScript counts them: only `Quotation::in_units` makes one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Quoted {
    /// Empty if the block has no words.
    pub text: String,
    pub marks: Vec<Mark>,
    /// Pictures, formulas, and references of its own.
    pub slots: Vec<Slot>,
    /// Of a task: is it done, or cancelled? So its box is ticked, and `Tick` opens it again.
    pub ticked: Option<bool>,
    /// It says more than this line.
    pub more: bool,
}

/// The same with the places as Rust counts them, in bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Quotation {
    pub text: String,
    pub marks: Vec<Mark>,
    pub slots: Vec<Slot>,
    pub ticked: Option<bool>,
    pub more: bool,
}

/// So many bytes of a line without end.
const MOST: usize = 1000;

/// The line of its words that stands there, however long, without the sign of a heading; nothing if it has no words.
pub fn words_quoted(block: &Block, kind: Kind, macros: &Macros) -> Range<usize> {
    let (said, marks) = (meaning(block, kind), paint_with(block, kind, macros));
    let Some((line, _)) = first_line(block.text(), &said, &marks, &slots(block, kind)) else { return 0..0 };
    let sign = marks.iter().find(|m| m.kind == MarkKind::Sign && m.from == line.start && said.heading.is_some());
    sign.map_or(line.start, |sign| sign.to.min(line.end))..line.end
}

/// The first line with words, and whether more come below it.
fn first_line(text: &str, said: &Meaning, marks: &[Mark], slots: &[Slot]) -> Option<(Range<usize>, bool)> {
    // lines of the block's own, and those that only begin or end something
    let mut quiet = said.own_lines(text);
    let around = |m: &Mark| {
        let from = text[..m.from].rfind('\n').map_or(0, |n| n + 1);
        from..text[m.to..].find('\n').map_or(text.len(), |n| m.to + n)
    };
    let only_begin = |m: &&Mark| matches!(m.kind, MarkKind::Fence | MarkKind::Language | MarkKind::Rule);
    quiet.extend(whole_lines(text, marks.iter().filter(only_begin).map(around).collect()));
    let mut at = 0;
    let lines = text.split('\n').map(|line| {
        let from = at;
        at += line.len() + 1;
        from..from + line.len()
    });
    let has_words = |line: &Range<usize>| {
        !text[line.clone()].trim().is_empty() && !quiet.iter().any(|q| q.start <= line.start && line.end <= q.end)
    };
    let mut lines = lines.filter(has_words);
    let line = lines.next()?;
    // a formula may go over several lines
    let there = slots.iter().filter(|slot| is_shown(slot, &line));
    let end = there.map(|s| text[s.to..].find('\n').map_or(text.len(), |n| s.to + n)).fold(line.end, usize::max);
    Some((line.start..end, lines.any(|l| l.start >= end)))
}

fn is_shown(slot: &Slot, line: &Range<usize>) -> bool {
    let is_seen = matches!(slot.what, SlotKind::Picture { .. } | SlotKind::Formula { .. } | SlotKind::Reference(_));
    is_seen && line.contains(&slot.from)
}

pub fn quoted(block: &Block, kind: Kind, macros: &Macros) -> Quotation {
    let text = block.text();
    let (marks, mut slots) = (paint_with(block, kind, macros), slots(block, kind));
    let Some((line, goes_on)) = first_line(text, &meaning(block, kind), &marks, &slots) else {
        return Quotation::default();
    };
    let end = line.end;
    slots.retain(|slot| is_shown(slot, &line));
    let long = line.start + MOST;
    let mut to = if end > long { text.floor_char_boundary(long) } else { end };
    to = slots.iter().find(|s| s.from < to && to < s.to).map_or(to, |s| s.from);
    slots.retain(|s| s.to <= to);
    let more = to < end || goes_on;
    let marks = marks.into_iter().filter(|m| m.from < to && m.to > line.start && is_of_words(&m.kind));
    let marks = marks.map(|m| Mark { from: m.from.max(line.start), to: m.to.min(to), kind: m.kind });
    let back = |at: usize| at - line.start;
    let marks: Vec<Mark> = marks.collect();
    let state = marks.iter().find_map(|m| if let MarkKind::State(state) = m.kind { Some(state) } else { None });
    Quotation {
        text: text[line.start..to].to_owned(),
        ticked: state.map(|s| !s.is_open()),
        marks: marks.into_iter().map(|m| Mark { from: back(m.from), to: back(m.to), ..m }).collect(),
        slots: slots.into_iter().map(|s| Slot { from: back(s.from), to: back(s.to), ..s }).collect(),
        more,
    }
}

/// Not of whole lines, and no larger letters: it stands among other words.
fn is_of_words(kind: &MarkKind) -> bool {
    !matches!(
        kind,
        MarkKind::Heading(_)
            | MarkKind::CodeBlock
            | MarkKind::CodeText(_)
            | MarkKind::Quote
            | MarkKind::Box(_)
            | MarkKind::Item
            | MarkKind::Fence
            | MarkKind::Rule
            | MarkKind::Table { .. }
            | MarkKind::Cell
            | MarkKind::Plain
    )
}

impl Quotation {
    pub fn in_units(self) -> Quoted {
        let text = &self.text;
        let units = |at: usize| text[..at].encode_utf16().count();
        let marks = self.marks.into_iter().map(|m| m.placed(&units)).collect();
        let slots = self.slots.into_iter().map(|s| Slot { from: units(s.from), to: units(s.to), ..s }).collect();
        Quoted { marks, slots, ticked: self.ticked, more: self.more, text: self.text }
    }

    /// As one reads it, without the state and the priority of a task.
    pub(crate) fn words(&self) -> String {
        let own = self.marks.iter().filter(|m| matches!(m.kind, MarkKind::State(_) | MarkKind::Priority(_)));
        let from = own.map(|m| m.to).max().unwrap_or(0);
        without_signs(&self.text, from..self.text.len(), &self.marks, &self.slots).trim().to_owned()
    }

    /// As one reads it, for lists that show words and nothing else.
    pub fn plain(&self) -> Reading {
        let read = |part| without_signs(&self.text, part, &self.marks, &self.slots);
        let all = read(0..self.text.len());
        let blank = all.len() - all.trim_start().len();
        let covered = self.marks.iter().filter(|m| m.kind == MarkKind::Cloze).map(|m| {
            let from = read(0..m.from).len().saturating_sub(blank);
            from..from + read(m.from..m.to).len()
        });
        Reading { words: all.trim().to_owned(), places: vec![], covered: covered.collect() }
    }
}
