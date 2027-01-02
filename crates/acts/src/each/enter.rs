use super::{Act, Type};
use crate::draft::{Done, Draft, Stop, without};
use crate::found::Found;
use crate::{Cursor, Reason};
use page::{By, OnEnter, Opening, Opens, Patch, PropertyName, next_item, on_enter, opening, set_property};
use rules::{BlockId, Change, Fresh, PageId, Place, Run, Spot, Stamp, Stand};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Splits the block at the spot, or adds a line in code, a quote and the like (`on_enter`), whose empty last line it leaves.
/// The first given stamp is the new block's, the second the line break's. The part above the cursor stays the block it was, with its children and everything that belongs to it.
/// A list in the text goes on with another line, one of numbered blocks with another block, and an empty one ends it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Enter {
    pub spot: Spot,
}

/// Enter in document mode (02): as `Enter` in lists, code, quotes and the like; in words it adds a line and splits nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct EnterInText {
    pub spot: Spot,
}

impl Act for EnterInText {
    fn pages(&self) -> Vec<PageId> {
        vec![self.spot.page]
    }
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let spot = behind_closing_signs(draft, self.spot);
        if spot != self.spot {
            return EnterInText { spot }.act(draft);
        }
        let as_usual = Enter { spot: self.spot };
        let breaks = Type { spot: self.spot, text: "\n".to_owned(), instead_of: None };
        if draft.stand(self.spot) == Stand::Never {
            return breaks.act(draft);
        }
        if let Stand::At { page, position, at } = draft.stand(self.spot) {
            let found = draft.at(page, position)?;
            let (block, kind) = (found.block(), found.kind());
            if next_item(block, kind, at).is_some()
                || matches!(on_enter(block, kind, at, &draft.settings.quiet), Some(OnEnter::Leaves(_)))
            {
                return as_usual.act(draft);
            }
            if on_enter(block, kind, at, &draft.settings.quiet).is_none_or(|on| matches!(on, OnEnter::Trails(_))) {
                return breaks.act(draft);
            }
        }
        as_usual.act(draft)
    }
}

/// Between the words of a link and the signs that closed themselves behind them: these stay with the words, and what is typed
/// next does not come before them.
fn behind_closing_signs(draft: &mut Draft, spot: Spot) -> Spot {
    let Stand::At { page, position, at } = draft.stand(spot) else { return spot };
    let Ok(found) = draft.at(page, position) else { return spot };
    let block = found.block();
    let begun = opening(block, found.kind(), at, By::Letters, &draft.settings.properties);
    let is_at_end = |o: &Opening| matches!(o.what, Opens::Page | Opens::Tag | Opens::Block) && o.words.end == at;
    begun.filter(is_at_end).map_or(spot, |o| Spot { behind: block.behind(o.whole.end), ..spot })
}

impl Act for Enter {
    fn pages(&self) -> Vec<PageId> {
        vec![self.spot.page]
    }
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let spot = behind_closing_signs(draft, self.spot);
        if spot != self.spot {
            return Enter { spot }.act(draft);
        }
        let (new, line_break) = (draft.stamps.block(), draft.stamps.one());
        let (page, position, at) = match draft.stand(self.spot) {
            Stand::NotHeld(_) => return Err(Stop::NotHere),
            Stand::Never => {
                let place = draft.last_place(self.spot.page);
                draft.make(Change::Put { place, blocks: vec![Fresh::empty(self.spot.block), Fresh::empty(new)] }); // R5
                return ends_in(draft, self, self.spot.page, new, &[line_break]);
            }
            Stand::At { page, position, at } => (page, position, at),
        };
        let block = draft.page(page)?.row()[position].id;
        if !draft.page(page)?.row()[position].is_here() {
            draft.make(Change::Wake { page, blocks: vec![block], letters: vec![] }); // R5
        }
        let found = draft.at(page, position)?;
        let said = found.meaning();
        let text = found.block().text();
        if let Some((patches, to)) = next_item(found.block(), found.kind(), at) {
            draft.patch(&found, patches);
            let now = draft.at(page, position)?;
            return goes_on_at(draft, self, now.spot(to), &[new.0, line_break]);
        }
        let begins = match on_enter(found.block(), found.kind(), at, &draft.settings.quiet) {
            Some(OnEnter::Leaves(part) | OnEnter::Trails(part)) => {
                draft.make(Change::Erase { letters: found.letters(part) });
                // with the empty line in it an Org drawer said nothing: whether the block is folded, or numbered
                let found = draft.at(page, position)?;
                return begins_behind(draft, self, &found, new, line_break);
            }
            Some(OnEnter::Opens(end)) => {
                draft.patch(&found, vec![Patch { part: at..at, text: format!("\n\n{end}") }]);
                let now = draft.at(page, position)?;
                return goes_on_at(draft, self, now.spot(at + 1), &[new.0, line_break]);
            }
            Some(OnEnter::Line(begins)) => Some(begins),
            None => found.is_head().then(String::new),
        };
        if let Some(begins) = begins {
            // nor does an empty line go above the properties of the page (chapter 05)
            if at == 0 && found.is_head() && said.drawers.iter().any(|d| d.lines.start == 0) {
                return Err(Stop::Refused(Reason::OverProperties));
            }
            let run = draft.stamps.take(1 + begins.len());
            let spot = Spot { page, block, behind: self.spot.behind };
            draft.make(Change::Type { spot, first: run.first, text: "\n".to_owned() + &begins });
            let to = Spot { behind: Some(run.last()), ..spot };
            for stamp in [new.0, line_break] {
                draft.make(Change::Lead { page: self.spot.page, stamps: Run::new(stamp, 1), to }); // C4
            }
            draft.cursor = Some(Cursor::At(to));
            return Ok(());
        }
        let is_numbered = said.is_numbered();
        if is_numbered && found.seen(&draft.settings.quiet).trim().is_empty() {
            draft.patch(&found, set_property(found.block(), found.kind(), &PropertyName::NUMBERED, None));
            return ends_in(draft, self, page, block, &[new.0, line_break]);
        }
        let (children, is_root) = (found.children(), draft.is_root(&found));
        if text.is_empty() && children.is_empty() && draft.parent(&found).is_some() && found.sister_below().is_none() {
            // an empty last child moves out, as in Logseq
            let place = Place { page, under: found.grandparent(), after: found.parent() };
            draft.make(Change::Move { page, roots: vec![block], place });
            return ends_in(draft, self, page, block, &[new.0, line_break]);
        }
        let first_child = Place { page, under: Some(block), after: None };
        if at == 0 && is_root {
            draft.puts(self.spot.page, first_child, new);
            return ends_in(draft, self, page, new, &[line_break]); // the words stay (C15)
        }
        if at == 0 && !text.is_empty() {
            let (under, after) = (found.parent(), found.sister_above().map(|s| s.id()));
            draft.puts(self.spot.page, Place { page, under, after }, new);
            if is_numbered {
                number(draft, page, new)?;
            }
            return ends_in(draft, self, page, block, &[line_break]);
        }
        let (place, is_beside) = place_behind(draft, &found);
        draft.puts(self.spot.page, place, new);
        let own: Vec<Run> = said.own_lines(text).into_iter().flat_map(|l| found.block().letters(l)).collect();
        let tail = without(&found.block().all_behind(self.spot.behind), &own);
        let has_words = said.words(text, at).into_iter().any(|part| !text[part].trim().is_empty());
        if !tail.is_empty() {
            draft.make(Change::Take { letters: found.these(tail), to: Spot { page, block: new, behind: None } });
        }
        ends_in(draft, self, page, new, &[line_break])?;
        if is_beside && is_numbered {
            number(draft, page, new)?;
        }
        if has_words {
            draft.written_by(page, new, said.author())?; // chapter 11
        }
        draft.clocked(page, new, None)
    }
}

/// Where the block goes that comes next: beside this one, or as its first child.
fn place_behind(draft: &Draft, found: &Found) -> (Place, bool) {
    let page = found.page.id;
    if found.is_head() {
        return (Place { page, under: None, after: None }, false);
    }
    let is_beside = !draft.is_root(found) && (found.children().is_empty() || found.meaning().folded());
    let (under, after) = if is_beside { (found.parent(), Some(found.id())) } else { (Some(found.id()), None) };
    (Place { page, under, after }, is_beside)
}

/// An empty block comes next.
fn begins_behind(draft: &mut Draft, wish: &Enter, found: &Found, new: BlockId, line_break: Stamp) -> Done {
    let (place, is_beside) = place_behind(draft, found);
    draft.puts(wish.spot.page, place, new);
    ends_in(draft, wish, found.page.id, new, &[line_break])?;
    if is_beside && found.meaning().is_numbered() {
        number(draft, found.page.id, new)?;
    }
    draft.clocked(found.page.id, new, None)
}

/// The cursor is at the start of this block, and what will be typed at unused stamps comes there (C4).
fn ends_in(draft: &mut Draft, wish: &Enter, page: PageId, block: BlockId, unused: &[Stamp]) -> Done {
    goes_on_at(draft, wish, Spot { page, block, behind: None }, unused)
}

/// As `ends_in`, but anywhere.
fn goes_on_at(draft: &mut Draft, wish: &Enter, to: Spot, unused: &[Stamp]) -> Done {
    for stamp in unused.iter().copied() {
        draft.make(Change::Lead { page: wish.spot.page, stamps: Run::new(stamp, 1), to });
    }
    draft.cursor = Some(Cursor::At(to));
    Ok(())
}

fn number(draft: &mut Draft, page: PageId, block: BlockId) -> Done {
    if let Some(found) = draft.find(page, block)? {
        draft.patch(&found, set_property(found.block(), found.kind(), &PropertyName::NUMBERED, Some("number")));
    }
    Ok(())
}
