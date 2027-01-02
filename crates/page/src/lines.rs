//! A block's text as the lines that could each be a block: a list without dashes, copied from somewhere.
use crate::meaning::{all_parts, own};
use crate::outline::outline;
use crate::{Kind, meaning, queries};
use lsdoc::ast::{Block as Part, ListItem};
use rules::Block;
use std::ops::Range;

/// One that would be a block. Lines that mean something only together (code, a table, a formula, a box) are one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// Where its first line begins in the text.
    pub from: usize,
    /// Its text, without the blanks and the bullet in front of it.
    pub text: Range<usize>,
}

/// The pieces of a block, in order. Blank lines are none, nor is what belongs to the block or, in the head, to the page:
/// `own`, as `Meaning::own_lines` has it.
pub fn pieces(block: &Block, kind: Kind) -> (Vec<Piece>, Vec<Range<usize>>) {
    let text = block.text();
    let own = meaning(block, kind).own_lines(text);
    let is_own = |l: &Range<usize>| own.iter().any(|o| o.start <= l.start && l.end <= o.end);
    let lines: Vec<Range<usize>> =
        lines_of(text).filter(|l| !is_own(l) && !text[l.clone()].trim().is_empty()).collect();
    let together = together(block, kind);
    let mut found: Vec<Piece> = Vec::new();
    let mut to = 0; // the end of the last piece
    for (i, line) in lines.iter().enumerate() {
        if line.start < to {
            continue;
        }
        let whole = together.iter().find(|t| t.start <= line.start && line.start < t.end);
        to = whole.map_or(line.end, |t| t.end.max(line.end));
        let begins = line.start + if i == 0 && line.start == 0 { 0 } else { bullet(&text[line.clone()], kind) };
        if begins < to {
            found.push(Piece { from: line.start, text: begins..to });
        }
    }
    (found, own)
}

/// Its first line means nothing without those below it: a table or code begins there.
pub fn begins_with_many(block: &Block, kind: Kind) -> bool {
    pieces(block, kind).0.first().is_some_and(|p| block.text()[p.text.clone()].trim_end().contains('\n'))
}

pub(crate) fn lines_of(text: &str) -> impl Iterator<Item = Range<usize>> {
    let mut at = 0;
    text.split('\n').map(move |line| {
        let range = at..at + line.len();
        at = range.end + 1;
        range
    })
}

/// The parts of more than one line that would mean something else line by line, also those in a quote or a list; from the
/// start of their first line.
pub(crate) fn together(block: &Block, kind: Kind) -> Vec<Range<usize>> {
    let text = block.text();
    let mut found: Vec<Range<usize>> = meaning(block, kind).code.into_iter().map(|c| c.lines).collect();
    let mut left = all_parts(block, kind);
    while let Some(part) = left.pop() {
        let span = match part {
            Part::Quote { literal: None, children, .. } => {
                left.extend(children);
                continue;
            }
            // where a part of an item stands, lsdoc doesn't say: then the whole list is one
            Part::List { items, .. } if items.iter().all(is_only_lines) => continue,
            Part::List { span, .. }
            | Part::Quote { span, .. }
            | Part::Src { span, .. }
            | Part::Custom { span, .. }
            | Part::Export { span, .. }
            | Part::CommentBlock { span, .. }
            | Part::RawHtml { span, .. }
            | Part::DisplayedMath { span, .. }
            | Part::Drawer { span, .. }
            | Part::Example { span, .. }
            | Part::LatexEnv { span, .. }
            | Part::Table { span, .. } => span,
            _ => None,
        };
        let Some(span) = span.map(own) else { continue };
        let start = text[..span.start].rfind('\n').map_or(0, |end| end + 1);
        found.push(start..span.start + text[span.start..span.end.min(text.len())].trim_end().len());
    }
    let of_many = queries(block, kind).into_iter().map(|q| q.part).filter(|part| text[part.clone()].contains('\n'));
    found.extend(of_many.map(|part| {
        let start = text[..part.start].rfind('\n').map_or(0, |end| end + 1);
        start..part.end + text[part.end..].find('\n').unwrap_or(text.len() - part.end)
    }));
    found
}

fn is_lines(part: &Part) -> bool {
    match part {
        Part::Paragraph { .. } => true,
        Part::List { items, .. } => items.iter().all(is_only_lines),
        _ => false,
    }
}

fn is_only_lines(item: &ListItem) -> bool {
    item.content.iter().all(is_lines) && item.items.iter().all(is_only_lines)
}

/// The blanks before a line and the bullet that would make it a block in a file.
fn bullet(line: &str, kind: Kind) -> usize {
    let blanks = line.len() - line.trim_start().len();
    let source = format!("{}\n", &line[blanks..]);
    let prefix = outline(&source, kind).get(1).and_then(|p| Some(p.lines.first()?.prefix.end));
    (blanks + prefix.unwrap_or(0)).min(line.len())
}

/// Would a line put behind this text belong to a quote in it, also one whose last lines have no `>` of their own?
pub fn is_in_quote(text: &str) -> bool {
    let above = text.strip_suffix('\n').unwrap_or(text);
    above.rsplit('\n').take_while(|line| !line.trim().is_empty()).any(|line| line.trim_start().starts_with('>'))
}
