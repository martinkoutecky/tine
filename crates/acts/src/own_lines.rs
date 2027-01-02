//! What belongs to a block, its properties, dates and time record, stays the block's whatever is written around it (P9): a
//! quote, a list or a code block that is begun above such lines would take them in. Then they go where they are the
//! block's own.
use crate::Cursor;
use crate::draft::{Done, Draft};
use crate::found::Found;
use page::{OwnLine, own_in_file, way_back};
use rules::{BlockId, Change, PageId, Run, Spot, Stand};
use std::ops::Range;

/// Lines of a block's own, and where they stand in its text.
type Own = (OwnLine, Range<usize>);

/// It is asked of what the act has made, so no act has to know of it; who changes one of the lines means it.
pub(crate) fn stay(draft: &mut Draft) -> Done {
    let mut touched: Vec<(PageId, BlockId)> = Vec::new();
    for change in &draft.edit.0 {
        match change {
            Change::Type { spot, .. } => touched.push((spot.page, spot.block)),
            Change::Erase { letters } => touched.push((letters.page, letters.block)),
            Change::Take { letters, to } => touched.extend([(letters.page, letters.block), (to.page, to.block)]),
            _ => {}
        }
    }
    touched.sort_unstable();
    touched.dedup();
    for (page, block) in touched {
        if let Some(was) = draft.was(page, block).filter(|f| !f.is_head()) {
            stay_of(draft, &was)?;
        }
    }
    Ok(())
}

/// The same of one block as it was, for an act that goes on with what belongs to it.
pub(crate) fn stay_of(draft: &mut Draft, was: &Found) -> Done {
    each_goes_back(draft, was, own_in_file(was.block(), was.kind()))
}

/// The same for what a block says that no file has said yet.
pub(crate) fn stay_in_file(draft: &mut Draft, block: &Found) -> Done {
    let mut said = own_in_memory(block);
    let read = own_in_file(block.block(), block.kind());
    said.retain(|own| !read.contains(own));
    each_goes_back(draft, block, said)
}

fn own_in_memory(block: &Found) -> Vec<Own> {
    if block.is_head() { vec![] } else { page::own_said(block.block(), block.kind()) }
}

/// Each line is known by its letters, in whichever block they stand by now. The place of one may hang on another that goes
/// after it: behind a quote a property is the block's own only as long as an `id::` stands before it. So all are looked at
/// again until none goes.
pub(crate) fn each_goes_back(draft: &mut Draft, was: &Found, own: Vec<Own>) -> Done {
    for _ in 0..=own.len() {
        if !goes_any_back(draft, was, &own)? {
            break;
        }
    }
    Ok(())
}

fn goes_any_back(draft: &mut Draft, was: &Found, own: &[Own]) -> Done<bool> {
    let mut is_any = false;
    // what a block has of its own by now, read once until the next change
    let mut read: Option<(BlockId, Vec<Own>)> = None;
    for (what, lines) in own {
        let Some((mut now, mut part)) = where_now(draft, was, lines)? else { continue };
        let is_line_end = |sign: Option<char>| sign.is_none_or(|c| c == '\n');
        let text = now.block().text();
        let (begins, ends) =
            (is_line_end(text[..part.start].chars().next_back()), is_line_end(text[part.end..].chars().next()));
        // what was typed right beside a date, a record or a line that one doesn't see are words, and get a line of their own;
        // beside a property they change it, and stay where they were typed
        let is_property = *what == OwnLine::Property;
        let is_unseen = |quiet| lines.start == 0 && was.unseen(quiet).first().is_some_and(|h| h.start == 0);
        if is_property && (!ends || !begins && !is_unseen(&draft.settings.quiet)) {
            continue;
        }
        let is_torn_behind = !ends && text[part.clone()].ends_with(':');
        let breaks = [is_torn_behind.then_some(part.end), (!begins).then_some(part.start)].into_iter().flatten();
        for spot in breaks.map(|at| now.spot(at)).collect::<Vec<_>>() {
            let first = draft.stamps.one();
            draft.make(Change::Type { spot, first, text: "\n".to_owned() });
            read = None;
        }
        if read.is_none() {
            let Some(found) = where_now(draft, was, lines)? else { continue };
            (now, part) = found;
        }
        if read.as_ref().is_none_or(|(block, _)| *block != now.id()) {
            read = Some((now.id(), own_in_file(now.block(), now.kind())));
        }
        if !read.iter().flat_map(|(_, own)| own).any(|(_, own)| own.start <= part.start && part.end <= own.end) {
            is_any |= goes_back(draft, &now, *what, part);
            read = None;
        }
    }
    Ok(is_any)
}

/// The block in which these lines stand as they were, and where; `None`: they were changed, or are gone.
fn where_now(draft: &mut Draft, was: &Found, lines: &Range<usize>) -> Done<Option<(Found, Range<usize>)>> {
    let there = draft.pages.letters(&was.letters(lines.clone()));
    let [there] = &there[..] else { return Ok(None) };
    let Some(now) = draft.find(there.page, there.block)? else { return Ok(None) };
    let part =
        now.part(&there.runs).filter(|part| now.block().text()[part.clone()] == was.block().text()[lines.clone()]);
    Ok(part.map(|part| (now, part)))
}

fn goes_back(draft: &mut Draft, now: &Found, what: OwnLine, part: Range<usize>) -> bool {
    let text = now.block().text();
    // the line end in front of them goes along
    let Some(line_end) = part.start.checked_sub(1) else { return false };
    let left = now.block().saying([&text[..line_end], &text[part.end..]].concat());
    let Some(room) = way_back(&left, now.kind(), what, &text[part.clone()]) else { return false };
    let is_first = room.before.is_empty();
    let at = if room.at > line_end { room.at + 1 + part.len() } else { room.at };
    let to = Spot { behind: now.block().behind(at), page: now.page.id, block: now.id() };
    let mut letters = now.letters(line_end..part.end);
    if is_first {
        letters = now.letters(part);
        letters.runs.extend(now.block().letters(line_end..line_end + 1));
    }
    let last = letters.runs.last().map(|run| run.last());
    draft.make(Change::Take { letters, to });
    // the line end that goes along is one of the signs that must stand around the lines; the others are new
    let others = if is_first { ("", "") } else { (&room.before[1..], room.after) };
    for (behind, text) in [(now.block().behind(line_end + 1), others.0), (last, others.1)] {
        if !text.is_empty() {
            let first = draft.stamps.take(text.len()).first;
            draft.make(Change::Type { spot: Spot { behind, ..to }, first, text: text.to_owned() });
        }
    }
    true
}

/// C14: where an act leaves the cursor, the next letter is a word. Right before a line of the block's own it would change that
/// line, so the cursor goes to the words below; not if whoever writes has just begun a line there, or had it there.
pub(crate) fn cursor_stays_out(draft: &mut Draft) -> Done {
    let Some(Cursor::At(spot)) = draft.cursor else { return Ok(()) };
    let is_typed = |change: &Change| match change {
        Change::Type { first, text, .. } => {
            spot.behind.is_some_and(|sign| Run::new(*first, text.len() as u32).holds(sign))
        }
        _ => false,
    };
    let Stand::At { page, position, at } = draft.pages.stand(spot) else { return Ok(()) };
    if draft.edit.0.iter().any(is_typed) || draft.wish.given.cursor == Cursor::At(spot) {
        return Ok(());
    }
    let found = Found { page: draft.page(page)?.clone(), position };
    let text = found.block().text();
    let begins_line = at == 0 || text[..at].ends_with('\n');
    if begins_line && page::own_said(found.block(), found.kind()).iter().any(|(_, own)| own.contains(&at)) {
        let said = found.meaning();
        let words = said
            .words(text, at)
            .first()
            .map_or_else(|| said.end_seen(text, &draft.settings.quiet), |words| words.start);
        draft.cursor = Some(Cursor::At(found.spot(words)));
    }
    Ok(())
}
