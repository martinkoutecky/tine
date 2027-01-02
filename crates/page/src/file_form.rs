//! The form a block has in its file (P3, P4). There is one way to find it: write the block, and read it.
use crate::card::head_to_be;
use crate::hidden::opened;
use crate::meaning::{alone, standing};
use crate::outline::{Part, outline, outline_of_file};
use crate::write::emit_text;
use crate::{Directory, GivenId, Kind, Look, PropertyName, meaning};
use lsdoc::Thing;
use rules::{Block, BlockId, Change, Edit, Fresh, Letters, Page, Place, Run, Spot, Stamp, Stamps};
use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

/// One of the blocks that a block is read as: its own words are these parts of the old text.
struct Piece {
    /// Counted from the old block.
    depth: u16,
    text: Vec<Range<usize>>,
    /// The line end in front of it, whose stamp the new block takes: so window, core and file call it the same.
    /// `None`: the old block itself.
    begins: Option<usize>,
}

/// What a block is read as; `None` if just as it is.
fn pieces(block: &Block, kind: Kind) -> Option<Vec<Piece>> {
    let (text, is_head) = (block.text(), block.is_head());
    let bullet = alone("", kind);
    let mut source = String::new();
    let mut lines = Vec::new(); // where each line begins in the source, and where in the text
    let mut at = 0;
    for (i, line) in text.split('\n').enumerate() {
        let before = match (i, is_head, kind) {
            (_, true, _) => "",
            (0, false, _) => bullet.as_str(),
            (_, false, Kind::Markdown) if !line.is_empty() => "  ",
            _ => "",
        };
        source.push_str(before);
        lines.push((source.len(), at));
        source.push_str(line);
        source.push('\n');
        at += line.len() + 1;
    }
    let all = outline(&source, kind);
    let own = if is_head { &all[..] } else { &all[1..] };
    if own.len() == 1 && own[0].text(&source) == text {
        return None;
    }
    let in_text = |source: usize| {
        let (from, to) = lines[lines.partition_point(|(from, _)| *from <= source) - 1];
        to + (source - from)
    };
    let mut found = Vec::new();
    for (i, part) in own.iter().enumerate() {
        let mut ranges: Vec<Range<usize>> = Vec::new();
        for (n, line) in part.lines[..part.said].iter().enumerate() {
            let (from, to) = (in_text(line.text.start), in_text(line.text.end));
            if n > 0 {
                ranges.push(line_end_before(text, from)..line_end_before(text, from) + 1);
            }
            ranges.push(from..to);
        }
        let begins = (i > 0).then(|| line_end_before(text, in_text(part.lines[0].text.start)));
        found.push(Piece { depth: part.depth, text: ranges, begins });
    }
    Some(found)
}

/// Where the part of the text ends that the file gives to this block, if that is not all.
pub(crate) fn first_part(block: &Block, kind: Kind) -> Option<usize> {
    let pieces = pieces(block, kind)?;
    pieces.first()?.text.iter().map(|part| part.end).max()
}

fn line_end_before(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').expect("only the first line has none before it")
}

fn runs(block: &Block, text: &[Range<usize>]) -> Vec<Run> {
    text.iter().flat_map(|r| block.letters(r.clone())).collect()
}

fn id_of(block: &Block, piece: &Piece) -> BlockId {
    piece.begins.map_or(block.id, |at| BlockId(block.letters(at..at + 1)[0].first))
}

/// The edit that gives a block the form in which its file would be read (P4): a line `- milk` becomes a child, a heading
/// line a block of its own, a missing closing line is added, blank lines at the end go, and an `id::` that is none, or
/// another block's, loses a colon. Empty if there is nothing to do. `second`: whose `id::` lost its colon.
/// Without a directory every id counts as free (C3).
pub fn file_form(
    page: &Page,
    block: BlockId,
    directory: Option<&Directory>,
    stamps: &mut Stamps,
) -> (Edit, Vec<BlockId>) {
    let kind = page.kind();
    let Some(position) = page.position(block) else { return Default::default() };
    let block = &page.row()[position];
    let mut edit = Edit::default();
    let found = pieces(block, kind);
    if let Some(pieces) = &found {
        split(page, position, pieces, &mut edit);
    } else if let Some(line) = missing_close(page, position, kind) {
        let first = stamps.take(line.len()).first;
        let spot = behind_all(page, block);
        edit.0.push(Change::Type { spot, first, text: line });
    }
    let all = 0..block.text().len();
    let whole = vec![Piece { depth: 0, text: vec![all], begins: None }];
    let mut apart = Vec::new();
    for piece in found.as_ref().unwrap_or(&whole) {
        let text: String = piece.text.iter().map(|r| &block.text()[r.clone()]).collect();
        let own = Block::of(id_of(block, piece), 0, text, runs(block, &piece.text));
        if let Some(colon) = false_id(page, &own, kind, directory) {
            edit.0.push(Change::Erase { letters: Letters { page: page.id, block: own.id, runs: vec![colon] } });
            apart.push(own.id);
        }
        edit.0.extend(dates_to_their_place(page, &own, kind));
    }
    (edit, apart)
}

/// New blocks for all pieces but the first; what stood under the old block then stands where the file has it.
fn split(page: &Page, position: usize, pieces: &[Piece], edit: &mut Edit) {
    let block = &page.row()[position];
    let is_head = position == 0;
    let here = |runs| Letters { page: page.id, block: block.id, runs };
    let above = if is_head { None } else { page.parent(position).map(|i| page.row()[i].id) };
    let mut line: Vec<BlockId> = if is_head { vec![] } else { vec![block.id] }; // the last piece of each depth
    for piece in &pieces[1..] {
        let depth = usize::from(piece.depth).min(line.len());
        let under = if depth == 0 { above } else { Some(line[depth - 1]) };
        let place = Place { page: page.id, under, after: line.get(depth).copied() };
        let id = id_of(block, piece);
        edit.0.push(Change::Put { place, blocks: vec![Fresh::empty(id)] });
        let to = Spot { page: page.id, block: id, behind: None };
        edit.0.push(Change::Take { letters: here(runs(block, &piece.text)), to });
        line.truncate(depth);
        line.push(id);
    }
    let children: Vec<_> = if is_head { vec![] } else { children(page, position) };
    if line.first().is_some_and(|last| *last != block.id) && !children.is_empty() {
        let place = Place { page: page.id, under: Some(line[0]), after: line.get(1).copied() };
        edit.0.push(Change::Move { page: page.id, roots: children, place });
    }
    let kept: Vec<_> = pieces.iter().flat_map(|p| p.text.iter().cloned()).collect();
    let mut rest = Vec::new();
    let mut at = 0;
    for range in kept.iter().chain([&(block.text().len()..block.text().len())]) {
        rest.push(at..range.start.max(at));
        at = at.max(range.end);
    }
    let erased = runs(block, &rest);
    if !erased.is_empty() {
        edit.0.push(Change::Erase { letters: here(erased) });
    }
}

fn children(page: &Page, position: usize) -> Vec<BlockId> {
    let depth = page.row()[position].depth + 1;
    let under = &page.row()[position + 1..page.end_of(position)];
    under.iter().filter(|b| b.is_here() && b.depth == depth).map(|b| b.id).collect()
}

/// The colon to take away from a typed `id::` that is no id or belongs to another block. One that came with a file
/// stays: the authority reads files, and it is also the one who makes pages.
fn false_id(page: &Page, block: &Block, kind: Kind, directory: Option<&Directory>) -> Option<Run> {
    let said = meaning(block, kind);
    let property = said.property(&PropertyName::ID)?;
    let id = GivenId::of(&property.value);
    let colon = property.line.start + block.text()[property.line.clone()].find(':')?;
    let colon = block.letters(colon..colon + 1)[0];
    let is_typed = colon.first.writer() != page.id.0.writer();
    let is_taken = directory.is_some_and(|d| d.is_taken(&id, block.id));
    (is_typed && (!id.is_usual() || is_taken)).then_some(colon)
}

/// Typed lines with a date go below the first line, the scheduled before the deadline (06). One that came with a file stays
/// where it is.
fn dates_to_their_place(page: &Page, block: &Block, kind: Kind) -> Option<Change> {
    let said = meaning(block, kind);
    let text = block.text();
    let first = text.find('\n')?;
    let is_of_dates =
        |line: &&str| ["SCHEDULED:", "DEADLINE:", "CLOSED:"].iter().any(|word| line.trim_start().starts_with(word));
    let there = first + text[first + 1..].split('\n').take_while(is_of_dates).map(|line| line.len() + 1).sum::<usize>();
    let is_typed = |line: &Range<usize>| block.letters(line.end - 1..line.end)[0].first.writer() != page.id.0.writer();
    let mut lines: Vec<_> = said.dates.iter().filter(|d| d.line.start > there && is_typed(&d.line)).collect();
    lines.sort_by_key(|d| {
        [PropertyName::SCHEDULED, PropertyName::DEADLINE].iter().position(|n| d.name == *n).unwrap_or(2)
    });
    let mut lines: Vec<_> = lines.into_iter().map(|d| d.line.start - 1..d.line.end).collect();
    lines.dedup(); // both may stand in one
    if lines.is_empty() {
        return None;
    }
    let scheduled = said.dates.iter().find(|d| d.name == PropertyName::SCHEDULED && d.line.start <= there);
    let at = scheduled.map_or(first, |d| d.line.end);
    let mut new = text.to_owned();
    let mut down = lines.clone();
    down.sort_by_key(|l| std::cmp::Reverse(l.start));
    down.into_iter().for_each(|l| new.replace_range(l, ""));
    new.insert_str(at, &lines.iter().map(|l| &text[l.clone()]).collect::<String>());
    // there it might lie in a code block or a quote that begins with the first line
    let dates = |text: String| meaning(&block.saying(text), kind).dates.len();
    let to = Spot { page: page.id, block: block.id, behind: block.behind(at) };
    let letters = Letters { page: page.id, block: block.id, runs: runs(block, &lines) };
    (dates(new) == said.dates.len()).then_some(Change::Take { letters, to })
}

/// Something is opened in this block, not closed, and a matching end stands further down: the line that closes it.
/// At the end, also behind what was erased there: if it comes back, it stands before the closing line.
fn behind_all(page: &Page, block: &Block) -> Spot {
    Spot { page: page.id, block: block.id, behind: block.behind_erased(block.text().len()) }
}

/// Does this text say on a page of the one kind what the other says on one of the other kind: one block, with as many properties,
/// dates, records and code? So no line of it has become a block, and none has gone from sight or come to be seen.
pub fn says_the_same((one, its): (&Block, Kind), (other, kind): (&Block, Kind)) -> bool {
    let of = |block: &Block, kind: Kind| {
        let said = meaning(block, kind);
        // that of Org is the signs of Markdown
        let names = said.property_lines().iter().map(|p| p.name.clone()).filter(|name| *name != PropertyName::HEADING);
        let mut names: Vec<PropertyName> = names.collect();
        names.sort_unstable();
        (names, said.records.len(), said.dates.len(), said.code.len())
    };
    // an empty line at its end no file has, and nobody misses it
    let without_end = other.saying(other.text().trim_end_matches('\n').to_owned());
    pieces(&without_end, kind).is_none() && of(one, its) == of(other, kind)
}

/// Is it read from its file just as it is, without another line to close it?
pub fn stands_so(page: &Page, block: BlockId) -> bool {
    let kind = page.kind();
    page.position(block).is_some_and(|position| {
        pieces(&page.row()[position], kind).is_none() && missing_close(page, position, kind).is_none()
    })
}

fn missing_close(page: &Page, position: usize, kind: Kind) -> Option<String> {
    let block = &page.row()[position];
    let closes = closing_lines(block, kind);
    if closes.is_empty() {
        return None;
    }
    let below: Vec<&Block> = page.row()[position + 1..].iter().filter(|b| b.is_here()).map(|b| &**b).collect();
    let empty = Block::new(page.head().id, 0, String::new(), block.id.0);
    let stands = |text: &str| {
        let mut changed = block.saying(text.to_owned());
        changed.depth = 0;
        let above = (position > 0).then_some(&empty);
        let row = above.into_iter().chain([&changed]).chain(below.iter().copied());
        let mut source = String::new();
        emit_text(&mut source, row, &Look::new(kind));
        outline(&source, kind).get(position.min(1)).is_some_and(|p| p.text(&source) == text)
    };
    if stands(block.text()) {
        return None;
    }
    closes.into_iter().map(|c| format!("\n{c}")).find(|c| stands(&format!("{}{c}", block.text())))
}

/// What would close what is left open at the end of this block, the innermost first.
fn closing_lines(block: &Block, kind: Kind) -> Vec<String> {
    const LINES: &[Thing] = &[
        Thing::CodeBlock,
        Thing::Raw,
        Thing::Box,
        Thing::FormulaBlock,
        Thing::Environment,
        Thing::Comment,
        Thing::Drawer,
    ];
    let open = standing(block, kind, block.text().len(), LINES).into_iter().rev().filter(|s| !s.is_closed);
    open.filter_map(|s| s.closes).collect()
}

/// Something is opened in this text and not closed: a matching end in a later block would swallow what is between (P3).
pub fn is_left_open(text: &str, kind: Kind) -> bool {
    let block = |n: u32, text: String| Block::new(BlockId(Stamp::new(0, n)), 0, text, Stamp::new(0, n));
    let head = block(1, String::new());
    closing_lines(&block(2, text.to_owned()), kind).iter().any(|close| {
        let row = [&head, &block(2, text.to_owned()), &block(3, format!("another\n{close}"))];
        let mut source = String::new();
        emit_text(&mut source, row.into_iter(), &Look::new(kind));
        outline(&source, kind).get(1).is_none_or(|p| p.text(&source) != text)
    })
}

/// A page as its file says it.
pub(crate) struct Settled {
    pub(crate) row: Vec<Arc<Block>>,
    pub(crate) source: String,
    /// Closing lines that were added.
    pub(crate) closing: Edit,
}

/// The page with each block in the form in which it will be read (P3); `Err`: one that cannot be written.
pub(crate) fn settled(page: &Page, look: &Look, stamps: &mut Stamps) -> Result<Settled, BlockId> {
    let mut row: Vec<_> = page.with_head().map(|b| opened(b, look.kind(), stamps)).collect();
    let mut closing = Edit::default();
    // it comes to an end: a block that is parted has fewer letters after, and each is closed once
    let mut closed = HashSet::new();
    loop {
        let mut source = String::new();
        emit_text(&mut source, row.iter().map(|b| &**b), look);
        let parts = outline_of_file(&source, look.kind());
        let same =
            |(i, p): (usize, &Part)| row.get(i).is_some_and(|b| b.depth == p.depth && b.text() == p.text(&source));
        let differs = parts.iter().enumerate().position(|p| !same(p));
        let Some(i) = differs.or((parts.len() < row.len()).then(|| parts.len() - 1)) else {
            return Ok(Settled { row, source, closing });
        };
        // an empty head is read as something else only by what the first block says
        let i = if i == 0 && row[0].text().is_empty() && row.len() > 1 { 1 } else { i };
        let block = row.get(i).unwrap_or(&row[row.len() - 1]).clone();
        if i >= row.len() {
            return Err(block.id);
        }
        let now = page.with_row(row.clone());
        if let Some((_, words)) = head_to_be(&now) {
            // somebody still writes in that block, and it becomes the head when he leaves it
            let first = row.remove(1);
            let text = first.text()[words.clone()].to_owned();
            row[0] = Arc::new(Block::of(row[0].id, 0, text, first.letters(words)).as_head());
        } else if let Some(pieces) = pieces(&block, look.kind()) {
            let blocks = pieces.iter().map(|p| {
                let text = p.text.iter().map(|r| &block.text()[r.clone()]).collect();
                Arc::new(Block::of(id_of(&block, p), block.depth + p.depth, text, runs(&block, &p.text)))
            });
            row.splice(i..=i, blocks.collect::<Vec<_>>());
        } else if let Some(line) = missing_close(&now, i, look.kind()).filter(|_| closed.insert(block.id)) {
            // empty lines at its end were left off above; the closing line stands behind them
            let is_whole =
                |own: &&Arc<Block>| own.text().strip_prefix(block.text()).is_some_and(|rest| rest.trim().is_empty());
            let block = page.block(block.id).filter(is_whole).unwrap_or(&block);
            let first = stamps.take(line.len()).first;
            let spot = behind_all(page, block);
            let mut letters = block.letters(0..block.text().len());
            letters.push(Run::new(first, line.len() as u32));
            row[i] = Arc::new(Block::of(block.id, row[i].depth, format!("{}{line}", block.text()), letters));
            closing.0.push(Change::Type { spot, first, text: line });
        } else {
            return Err(block.id);
        }
    }
}
