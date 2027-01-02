//! A block's text as one reads it where the cursor is not (chapter 02): for lists that show it to choose by.
use crate::{
    GivenId, Kind, Mark, MarkKind, PropertyLinks, SlotKind, Source, embeds, links_in_values, meaning, paint, slots,
    visible,
};
use rules::Block;
use std::ops::Range;

/// The words of a block as one reads them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    pub words: String,
    /// Where in them the places are that were sought.
    pub places: Vec<Range<usize>>,
    /// Where the words of a cloze are, which nobody sees until he asks.
    pub covered: Vec<Range<usize>>,
}

impl Reading {
    fn of(words: &str) -> Self {
        Reading { words: words.to_owned(), ..Reading::default() }
    }
}

/// What a user sees of the block, without the signs of the markup, and where in it `places` finds what was sought in the text
/// with its signs. Signs in which something of that stands are kept, with the others of the same link or word: a hit is seen.
/// `quoted`: the words of the block with this `id::`, which stand at a reference to it; `None`, if they are not known.
pub fn as_read(
    block: &Block,
    kind: Kind,
    properties: &PropertyLinks,
    quoted: &dyn Fn(&GivenId) -> Option<Reading>,
    places: impl Fn(&str) -> Vec<Range<usize>>,
) -> Reading {
    let text = visible(block, kind);
    let found = places(&text);
    let mut marks = paint(block, kind);
    marks.extend(links_in_values(block, kind, properties));
    let hidden = meaning(block, kind).hidden(block.text());
    let seen = |at: usize| at - hidden.iter().map(|h| h.end.min(at).saturating_sub(h.start)).sum::<usize>();
    let marks: Vec<Mark> = marks.into_iter().map(|m| Mark { from: seen(m.from), to: seen(m.to), ..m }).collect();
    let (signs, others): (Vec<_>, Vec<_>) = marks.into_iter().partition(|m| m.kind == MarkKind::Sign);
    // what a sign belongs to
    let of = |sign: &Mark| {
        let around = others.iter().filter(|m| m.from <= sign.from && sign.to <= m.to);
        around.map(|m| m.from..m.to).min_by_key(|m| m.len())
    };
    let is_sought = |sign: &Mark| found.iter().any(|p| p.start < sign.to && sign.from < p.end);
    let kept: Vec<_> = signs.iter().filter(|s| is_sought(s)).map(of).collect();
    let references = slots(block, kind).into_iter().filter_map(|slot| match &slot.what {
        SlotKind::Reference(id) => Some((slot.from..slot.to, quoted(id)?)),
        _ => None,
    });
    let brought = embeds(block, kind).into_iter().filter_map(|embed| match &embed.source {
        Source::Block(id) => Some((embed.part, quoted(id)?)),
        Source::Page(name) => Some((embed.part, Reading::of(name))),
    });
    let quotes = references.chain(brought).map(|(part, said)| (seen(part.start)..seen(part.end), said));
    let quotes = quotes.chain(between_cells(&text, &others));
    let is_free = |part: &Range<usize>| !found.iter().any(|p| p.start < part.end && part.start < p.end);
    let quotes: Vec<(Range<usize>, Reading)> = quotes.filter(|(part, _)| is_free(part)).collect();
    let is_quoted = |s: &Mark| quotes.iter().any(|(part, _)| part.start <= s.from && s.to <= part.end);
    let is_gone =
        |s: &&Mark| s.from < s.to && !text[s.from..s.to].contains('\n') && !kept.contains(&of(s)) && !is_quoted(s);
    // what goes, and what stands there instead
    let mut gone: Vec<(Range<usize>, String)> =
        signs.iter().filter(is_gone).map(|s| (s.from..s.to, String::new())).collect();
    gone.extend(quotes.iter().map(|(part, said)| (part.clone(), said.words.clone())));
    gone.sort_by_key(|(part, _)| part.start);
    gone.dedup_by(|(next, words), (last, before)| {
        let is_one = words.is_empty() && before.is_empty() && last.end >= next.start;
        if is_one {
            last.end = last.end.max(next.end);
        }
        is_one
    });
    let read = |at: usize| {
        let more: usize = gone.iter().filter(|(g, _)| g.end <= at).map(|(_, words)| words.len()).sum();
        at + more - gone.iter().map(|(g, _)| g.end.min(at).saturating_sub(g.start)).sum::<usize>()
    };
    let mut covered: Vec<_> =
        others.iter().filter(|m| m.kind == MarkKind::Cloze).map(|m| read(m.from)..read(m.to)).collect();
    for (part, said) in &quotes {
        let from = read(part.start);
        covered.extend(said.covered.iter().map(|part| from + part.start..from + part.end));
    }
    covered.sort_by_key(|part| part.start);
    let places = found.iter().map(|p| read(p.start)..read(p.end)).collect();
    let mut words = String::with_capacity(text.len());
    let mut from = 0;
    for (part, instead) in &gone {
        words.push_str(&text[from..part.start]);
        words.push_str(instead);
        from = part.end;
    }
    words.push_str(&text[from..]);
    Reading { words, places, covered }
}

/// What stands for the signs of a table: a point between the words of two cells, and each row in a line of its own.
fn between_cells(text: &str, marks: &[Mark]) -> Vec<(Range<usize>, Reading)> {
    let mut gaps = Vec::new();
    for table in marks.iter().filter(|m| matches!(m.kind, MarkKind::Table { .. })) {
        let cells = marks.iter().filter(|m| m.kind == MarkKind::Cell && table.from <= m.from && m.to <= table.to);
        let mut words: Vec<Range<usize>> = cells
            .filter_map(|cell| {
                let all = text[cell.from..cell.to].strip_prefix('|')?;
                let from = cell.to - all.trim_start().len();
                Some(from..from + all.trim().len()).filter(|part| !part.is_empty())
            })
            .collect();
        words.sort_by_key(|part| part.start);
        let mut last = None;
        for part in words {
            let gap = last.unwrap_or(table.from)..part.start;
            let between = match last {
                None => "",
                Some(_) if text[gap.clone()].contains('\n') => "\n",
                Some(_) => " · ",
            };
            gaps.push((gap, Reading::of(between)));
            last = Some(part.end);
        }
        if let Some(last) = last {
            gaps.push((last..table.to, Reading::of("")));
        }
    }
    gaps.retain(|(gap, _)| !gap.is_empty());
    gaps
}
