//! The lines of a block that are not its words, as its file gives them to it: properties, dates and time records (P9).
use crate::file_form::first_part;
use crate::patch::{is_read, rooms};
use crate::{Drawer, Kind, Meaning, OwnLine, PropertyName, Room, meaning};
use rules::Block;
use std::ops::Range;

/// Each with all its lines, in their order. What a quote, a list or a code block above takes in is not among them.
pub fn own_in_file(block: &Block, kind: Kind) -> Vec<(OwnLine, Range<usize>)> {
    // the file gives the head its text whole, also lines that would be blocks under another
    let end = first_part(block, kind).filter(|_| !block.is_head()).unwrap_or(block.text().len());
    let text = &block.text()[..end];
    if end == block.text().len() {
        return own_said(block, kind);
    }
    own(&meaning(&block.saying(text.to_owned()), kind))
}

/// The same as the text says it, whatever the file makes of a list in it.
pub fn own_said(block: &Block, kind: Kind) -> Vec<(OwnLine, Range<usize>)> {
    own(&meaning(block, kind))
}

fn own(said: &Meaning) -> Vec<(OwnLine, Range<usize>)> {
    let what_of =
        |name: &PropertyName| if *name == PropertyName::SCHEDULED { OwnLine::Scheduled } else { OwnLine::Date };
    let dates = said.dates.iter().map(|d| (what_of(&d.name), d.line.clone()));
    // one with its signs is put somewhere as a record is
    let what = |drawer: &Drawer| if drawer.opens().is_some() { OwnLine::Record } else { OwnLine::Property };
    let drawers = said.drawers.iter().map(|d| (what(d), d.lines.clone()));
    let records = said.records.iter().map(|lines| (OwnLine::Record, lines.clone()));
    let mut found: Vec<_> = dates.chain(drawers).chain(records).collect();
    found.sort_by_key(|(_, lines)| (lines.start, std::cmp::Reverse(lines.end)));
    found.dedup_by(|below, above| below.1.start < above.1.end);
    // the file closes a code block that nothing closes here, and then they are code
    found.retain(|(_, lines)| !said.code.iter().any(|c| c.lines.start < lines.start && lines.end <= c.lines.end));
    found
}

/// Where these lines, which the file would not give to the block, are its own, and all the others still are. `left`: the block
/// without them.
pub fn way_back(left: &Block, kind: Kind, what: OwnLine, lines: &str) -> Option<Room> {
    rooms(left, kind, what).find(|room| is_read(left, kind, &room.with(lines), lines))
}

/// The text with its own lines where the file would give them to the block. Those for which there is no such place stay.
pub(crate) fn own_in_place(text: String, kind: Kind) -> String {
    let block = |text: &str| {
        let nobody = rules::Stamp::new(0, 0);
        Block::new(rules::BlockId(nobody), 0, text.to_owned(), nobody)
    };
    let first = block(&text);
    let read = own_in_file(&first, kind);
    let taken_in = own_said(&first, kind).into_iter().filter(|own| !read.contains(own));
    taken_in.fold(text.clone(), |now, (what, lines)| {
        let lines = &text[lines];
        let Some(at) = now.find(&format!("\n{lines}")) else { return now };
        let mut left = now.clone();
        left.replace_range(at..at + 1 + lines.len(), "");
        let Some(room) = way_back(&block(&left), kind, what, lines) else { return now };
        left.insert_str(room.at, &room.with(lines).text);
        left
    })
}

/// Asked at each letter, so without the parser: `false` only where no property, date or time record can be.
pub fn may_have_own_lines(text: &str) -> bool {
    ["\n:", ":: ", ": <", ": ["].iter().any(|sign| text.contains(sign))
}
