//! What one sees of a block's text away from the cursor, for finding on the page (chapter 07).
use crate::alike::{fold, places_of};
use crate::{Kind, Macros, MarkKind, embeds, meaning, paint_with, queries, slots};
use rules::Block;
use serde::{Deserialize, Serialize};
use std::ops::Range;
use ts_rs::TS;

/// What is sought, as one piece.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Sought {
    pub text: String,
    /// Case and accents count.
    pub exactly: bool,
}

/// Where it stands in the text of the block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sighted {
    pub part: Range<usize>,
    /// Nothing that isn't seen lies in it.
    pub whole: bool,
}

/// The words, without hidden lines and signs, and the way back into the text.
#[derive(Debug)]
pub struct Sight {
    text: String,
    folded: String,
    /// Where each stretch begins: in the words, in the block.
    stretches: Vec<(usize, usize)>,
    /// It names blocks or pages that are shown under it or in its place.
    pub embeds: usize,
    /// It has a query, whose answer stands under it.
    pub asks: bool,
}

/// Stands for something that is seen and is no text: no words lead across it.
const BOX: char = '\u{fffc}';

pub fn sight(block: &Block, kind: Kind, macros: &Macros, accents_count: bool) -> Sight {
    let text = block.text();
    let mut cuts: Vec<(Range<usize>, bool)> =
        meaning(block, kind).hidden(text).into_iter().map(|line| (line, false)).collect();
    let embeds = embeds(block, kind);
    cuts.extend(embeds.iter().map(|e| (e.part.clone(), true)));
    cuts.extend(slots(block, kind).into_iter().filter(|s| s.from < s.to).map(|s| (s.from..s.to, true)));
    cuts.extend(paint_with(block, kind, macros).into_iter().filter_map(|m| Some((m.from..m.to, is_other(&m.kind)?))));
    cuts.sort_by_key(|(part, _)| (part.start, std::cmp::Reverse(part.end)));
    let mut sight = Sight {
        text: String::with_capacity(text.len()),
        folded: String::new(),
        stretches: Vec::new(),
        embeds: embeds.len(),
        asks: !queries(block, kind).is_empty(),
    };
    let mut at = 0;
    for (part, is_box) in cuts {
        if part.end <= at {
            continue;
        }
        sight.goes_on(text, at..part.start);
        if is_box {
            sight.stretches.push((sight.text.len(), part.start));
            sight.text.push(BOX);
        }
        at = part.end;
    }
    sight.goes_on(text, at..text.len());
    sight.folded = String::from_utf8(fold(&sight.text, accents_count)).unwrap_or_default();
    sight
}

/// `None`: the letters are seen as they are; `true`: others stand in their place.
fn is_other(kind: &MarkKind) -> Option<bool> {
    match kind {
        MarkKind::Sign => Some(false),
        MarkKind::Becomes { .. } | MarkKind::Bullet(_) | MarkKind::Shown(_) | MarkKind::BoxName(_) => Some(true),
        MarkKind::Check(_) | MarkKind::Rule => Some(true),
        _ => None,
    }
}

impl Sight {
    fn goes_on(&mut self, text: &str, part: Range<usize>) {
        if part.start < part.end {
            self.stretches.push((self.text.len(), part.start));
            self.text.push_str(&text[part]);
        }
    }

    /// In order; none touches the letters of another.
    pub fn places(&self, sought: &Sought, accents_count: bool) -> Vec<Sighted> {
        if !sought.exactly && !self.folded.contains(&folded(&sought.text, accents_count)) {
            return Vec::new();
        }
        let in_block = |stretch: usize, at: usize| self.stretches[stretch].1 + at - self.stretches[stretch].0;
        let one = |found: Range<usize>| {
            let first = self.stretches.partition_point(|(from, _)| *from <= found.start) - 1;
            let last = self.stretches.partition_point(|(from, _)| *from < found.end) - 1;
            Sighted { part: in_block(first, found.start)..in_block(last, found.end), whole: first == last }
        };
        places_of(&self.text, sought, accents_count).into_iter().map(one).collect()
    }
}

fn folded(text: &str, accents_count: bool) -> String {
    String::from_utf8(fold(text, accents_count)).unwrap_or_default()
}
