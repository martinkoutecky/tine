use super::Act;
use crate::draft::{Done, Draft, Stop};
use crate::found::Found;
use crate::own_lines::stay_of;
use crate::{Cursor, Reason, Told};
use page::{GivenId, Meaning, OwnLine, Property, PropertyName, Quiet, is_in_quote, room_for, set_property};
use rules::{BlockId, Change, PageId, Place, Spot};
use serde::{Deserialize, Serialize};
use std::ops::Range;
use ts_rs::TS;

/// Backspace at the start of `lower`, or Delete at the end of `upper`: two rows drawn next to each other in one section,
/// as the user saw them. `upper` is `None` for the first row of a section. Whether they may be joined, the act says (C10).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Join {
    pub page: PageId,
    pub upper: Option<BlockId>,
    pub lower: BlockId,
}

/// Why two blocks can't be one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Clash {
    LinksToBoth,
    /// There is nothing to join it with.
    OnlyOne,
    /// One of several is a query, an embed, a grid or a highlight, and would be none among other lines.
    NotOnlyWords,
    State,
    Property(String),
}

impl Act for Join {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let Some(upper) = self.upper else { return Err(Stop::Refused(Reason::NothingAbove)) };
        let (Some(upper), Some(lower)) = (draft.find(self.page, upper)?, draft.find(self.page, self.lower)?) else {
            return Ok(()); // one of them is gone by now
        };
        if draft.is_root(&lower) {
            return Err(Stop::Refused(Reason::NothingAbove));
        }
        joined(draft, &Half::of(&upper, &draft.settings.quiet), &Half::of(&lower, &draft.settings.quiet), false)
    }
}

/// Several blocks become the first of them, one line each (chapter 02): the same as `Join`, one after the other, and refused as
/// a whole. What stood under them stands under the first, in order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct JoinLines {
    pub page: PageId,
    pub blocks: Vec<BlockId>,
}

impl Act for JoinLines {
    on_its_page!();
    no_own_text!();
    fn act(&self, draft: &mut Draft) -> Done {
        let roots = draft.roots(self.page, &self.blocks)?;
        if roots.iter().any(|r| page::Slot::is_whole_block(r.block(), r.kind())) {
            return Err(Stop::Refused(Reason::CannotJoin(Clash::NotOnlyWords)));
        }
        let Some((first, others)) = roots.split_first().filter(|(_, others)| !others.is_empty()) else {
            return Err(Stop::Refused(Reason::CannotJoin(Clash::OnlyOne)));
        };
        for other in others {
            let (Some(first), Some(other)) = (draft.find(self.page, first.id())?, draft.find(self.page, other.id())?)
            else {
                return Ok(());
            };
            joined(draft, &Half::of(&first, &draft.settings.quiet), &Half::of(&other, &draft.settings.quiet), true)?;
        }
        if let Cursor::Selects { .. } = draft.wish.given.cursor {
            draft.cursor = Some(Cursor::Selects { page: first.page.id, blocks: vec![first.id()] });
        }
        Ok(())
    }
}

/// One of the two, with what its text says.
struct Half<'a> {
    found: &'a Found,
    text: &'a str,
    said: Meaning,
    /// Its words, or its code, are nothing.
    is_empty: bool,
}

impl<'a> Half<'a> {
    fn of(found: &'a Found, quiet: &Quiet) -> Self {
        let (text, said) = (found.block().text(), found.meaning());
        let seen = found.seen(quiet);
        // signs that begin code and have no end yet are nothing, but what is written behind them is words
        let is_only_signs = ["```", "~~~"].contains(&seen.trim());
        let is_all = |c: &page::Code| text[c.lines.clone()].trim() == seen.trim();
        let is_empty_code = || page::codes(found.block(), found.kind()).first().is_some_and(|c| c.is_empty(text));
        let is_empty = seen.trim().is_empty() || is_only_signs || said.code.iter().any(is_all) && is_empty_code();
        let mut half = Half { found, text, said, is_empty };
        let has_properties = half.properties().next().is_some();
        half.is_empty &= !has_properties;
        half
    }

    /// Behind the last word: before the lines at the end that are the block's own.
    fn end_of_words(&self) -> usize {
        self.said.end_of_words(self.text)
    }

    /// The end of state and priority, if there are any; the blank behind them belongs to them.
    fn end_of_marks(&self) -> Option<usize> {
        let state = self.said.state.as_ref().map(|s| s.1.end);
        state.max(self.said.priority.as_ref().map(|p| p.end))
    }

    /// Where the words begin, also if there are none.
    fn title(&self) -> usize {
        let has_only_marks = self.end_of_marks() == Some(self.said.title);
        self.said.title + usize::from(has_only_marks && self.text[self.said.title..].starts_with(' '))
    }

    /// The words, without state, priority and heading.
    fn words(&self) -> Vec<Range<usize>> {
        self.said.words(self.text, self.title())
    }

    /// The properties that must not go unseen; one block has one of each name.
    fn properties(&self) -> impl Iterator<Item = &Property> {
        self.said.property_lines().iter().filter(|p| p.name != PropertyName::ID && !p.name.goes_with_its_block())
    }
}

/// `as_line`: the upper one stays, whatever it says, and the words of the other begin a line of their own behind all it has.
fn joined(draft: &mut Draft, upper: &Half, lower: &Half, as_line: bool) -> Done {
    if lower.found.is_head() || (upper.found.is_head() && !lower.is_empty) {
        return Err(Stop::Refused(Reason::NothingAbove));
    }
    if upper.is_empty && !lower.is_empty && !as_line && !draft.is_root(upper.found) {
        // the empty one goes
        keep_id(draft, upper, lower)?;
        take_records(draft, upper, lower.found, true)?;
        take_children(draft, lower.found, upper.found)?;
        draft.make(Change::Remove { page: upper.found.page.id, blocks: vec![upper.found.id()] });
        draft.cursor = Some(Cursor::At(Spot { page: lower.found.page.id, block: lower.found.id(), behind: None }));
        return Ok(());
    }
    // the record first: a place for an empty one is hard to find once there are words below it
    take_records(draft, lower, upper.found, false)?;
    let Some(now) = draft.find(upper.found.page.id, upper.found.id())? else { return Ok(()) };
    let upper = &Half::of(&now, &draft.settings.quiet);
    let end = upper.found.spot(upper.end_of_words());
    if !lower.is_empty {
        clashes(upper, lower)?;
        let is_below = as_line && !upper.words().is_empty();
        let mut weave = Weave::into(upper.found);
        let at = if is_below { upper.text.len() } else { upper.end_of_words() };
        take_words(upper, lower, at, is_below, &mut weave);
        weave.make(draft);
        // a quote or the like in them would swallow what belongs to the upper one, and what comes to it now
        stay_of(draft, upper.found)?;
        take_dates(draft, upper, lower)?;
        let is_new = |p: &&Property| upper.said.property(&p.name).is_none();
        carry_properties(draft, lower, lower.properties().filter(is_new), upper.found)?;
    }
    keep_id(draft, lower, upper)?;
    take_children(draft, upper.found, lower.found)?;
    draft.make(Change::Remove { page: lower.found.page.id, blocks: vec![lower.found.id()] });
    if !as_line {
        // a letter behind the end of code would open it again
        let is_code_above = upper.said.code.iter().any(|c| c.lines.end == upper.end_of_words());
        let first = lower.words().into_iter().next().filter(|_| is_code_above);
        let now = draft.find(upper.found.page.id, upper.found.id())?;
        let below = first.zip(now).and_then(|(words, now)| {
            let part = now.part(&lower.found.block().letters(words))?;
            Some(now.spot(part.start))
        });
        draft.cursor = Some(Cursor::At(below.unwrap_or(end)));
    }
    let before = upper.said.state.as_ref().or(lower.said.state.as_ref());
    draft.clocked(upper.found.page.id, upper.found.id(), before.map(|s| s.0))
}

/// Two values of which one block can have only one.
fn clashes(upper: &Half, lower: &Half) -> Done {
    let clash = |c| Err(Stop::Refused(Reason::CannotJoin(c)));
    if let (Some((a, _)), Some((b, _))) = (&upper.said.state, &lower.said.state)
        && a != b
    {
        return clash(Clash::State);
    }
    if let (Some(a), Some(b)) = (&upper.said.priority, &lower.said.priority)
        && upper.text[a.clone()] != lower.text[b.clone()]
    {
        return clash(Clash::Property("priority".to_owned()));
    }
    // of properties the last counts, of dates the first; one that doesn't count must not go unseen either
    let differs = |p: &&Property| {
        let is_date = [PropertyName::SCHEDULED, PropertyName::DEADLINE].contains(&p.name);
        let (own, other) = if is_date {
            (upper.said.date(&p.name), lower.said.date(&p.name))
        } else {
            (upper.said.property(&p.name), lower.said.property(&p.name))
        };
        let is_other = |a: &Property, b: &Property| a.value.trim() != b.value.trim();
        own.is_some_and(|own| is_other(own, p) || other.is_some_and(|other| is_other(own, other)))
    };
    let dates = lower.said.dates.iter().filter(|d| d.name != PropertyName::CLOSED);
    match dates.chain(lower.properties()).find(differs) {
        Some(property) => clash(Clash::Property(property.spelled.clone())),
        None => Ok(()),
    }
}

/// They come to `at` in the upper one.
fn take_words<'a>(upper: &Half, lower: &Half<'a>, at: usize, as_line: bool, weave: &mut Weave<'a>) {
    let (words, title) = (lower.words(), upper.title());
    let front = |has: bool, part: Option<&Range<usize>>| part.filter(|_| !has).cloned();
    let state = front(upper.said.state.is_some(), lower.said.state.as_ref().map(|s| &s.1));
    let priority = front(upper.said.priority.is_some(), lower.said.priority.as_ref());

    let with_blank = |mark: Range<usize>| {
        let has_blank = lower.text[mark.end..].starts_with(' ');
        let piece = Piece::From(lower.found, mark.start..mark.end + usize::from(has_blank));
        std::iter::once(piece).chain((!has_blank).then_some(Piece::New(" ")))
    };
    let is_over_line = (state.is_some() || priority.is_some()) && upper.said.begins_with_line();
    if let Some(state) = state {
        let at = upper.said.priority.as_ref().map_or(title, |p| p.start);
        with_blank(state).for_each(|p| weave.at(at, p));
    }
    let is_blank_missing = upper.end_of_marks() == Some(title) && (priority.is_some() || !words.is_empty());
    if is_blank_missing {
        weave.at(title, Piece::New(" "));
    }
    if let Some(priority) = priority {
        with_blank(priority).for_each(|p| weave.at(title, p));
    }
    if is_over_line {
        weave.at(title, Piece::New("\n"));
    }

    // a fence stays a line of its own
    let is_code_above = upper.said.code.iter().any(|c| c.lines.end == at);
    let is_code_below = words.first().is_some_and(|w| lower.said.code.iter().any(|c| c.lines.start == w.start));
    // and is none in a quote, which only a blank line ends
    let ends_quote = at > 0 && !lower.said.code.is_empty() && is_in_quote(&upper.text[title.min(at)..at]);
    if ends_quote {
        weave.at(at, Piece::New("\n\n"));
    } else if at > 0 && (as_line && !words.is_empty() || at > upper.end_of_words() || is_code_above || is_code_below) {
        weave.at(at, Piece::New("\n"));
    }
    words.into_iter().for_each(|w| weave.at(at, Piece::From(lower.found, w)));
    if at == 0 && !upper.text.is_empty() && !upper.text.starts_with('\n') {
        weave.at(at, Piece::New("\n"));
    }
}

/// A line with dates comes as it is. If the upper block says one of them already, only what else stands in the line comes: it
/// may be words.
fn take_dates(draft: &mut Draft, upper: &Half, lower: &Half) -> Done {
    let mut left = &lower.said.dates[..];
    while let Some(first) = left.first() {
        let count = left.iter().take_while(|d| d.line == first.line).count();
        let (dates, others) = left.split_at(count);
        left = others;
        let is_there = |d: &&Property| {
            upper.said.dates.iter().any(|own| own.name == d.name && own.value == d.value) // two times of closing are both kept
        };
        let mut parts = Vec::new();
        let mut at = first.line.start;
        for date in dates.iter().filter(is_there) {
            let Some((part, _)) = date.parts_of_date(lower.text) else { continue };
            parts.push(at..part.start);
            at = part.end + lower.text[part.end..first.line.end].len()
                - lower.text[part.end..first.line.end].trim_start().len();
        }
        parts.push(at..first.line.end);
        parts.retain(|p| !lower.text[p.clone()].trim().is_empty());
        let what = match dates.iter().find(|d| !is_there(d)) {
            Some(date) => date.own_line(lower.text),
            None if parts.is_empty() => continue,
            None => {
                // words alone go behind the others
                let Some(now) = draft.find(upper.found.page.id, upper.found.id())? else { return Ok(()) };
                let mut weave = Weave::into(&now);
                let at = Half::of(&now, &draft.settings.quiet).end_of_words();
                weave.at(at, Piece::New("\n"));
                parts.into_iter().for_each(|p| weave.at(at, Piece::From(lower.found, p)));
                weave.make(draft);
                continue;
            }
        };
        carry(draft, lower.found, vec![parts], upper.found, what)?;
    }
    Ok(())
}

fn carry_properties<'a>(
    draft: &mut Draft,
    from: &Half,
    properties: impl Iterator<Item = &'a Property>,
    to: &Found,
) -> Done {
    let is_in_drawer = |p: &&Property| p.own_line(from.text) == OwnLine::InDrawer;
    let (inside, others): (Vec<_>, Vec<_>) = properties.partition(is_in_drawer);
    for (properties, what) in [(others, OwnLine::Property), (inside, OwnLine::InDrawer)] {
        carry(draft, from.found, properties.iter().map(|p| vec![p.line.clone()]).collect(), to, what)?;
    }
    Ok(())
}

/// Lines of one block, each of some parts, are put where they mean the same in the other.
fn carry(draft: &mut Draft, from: &Found, lines: Vec<Vec<Range<usize>>>, to: &Found, what: OwnLine) -> Done {
    let Some(to) = draft.find(to.page.id, to.id())? else { return Ok(()) };
    if lines.is_empty() {
        return Ok(());
    }
    let Some(room) = room_for(to.block(), to.kind(), what) else { return Err(Stop::Refused(Reason::CannotGoThere)) };
    let mut weave = Weave::into(&to);
    weave.at(room.at, Piece::New(room.before));
    for (i, line) in lines.into_iter().enumerate() {
        if i > 0 {
            weave.at(room.at, Piece::New("\n"));
        }
        line.into_iter().for_each(|part| weave.at(room.at, Piece::From(from, part)));
    }
    weave.at(room.at, Piece::New(room.after));
    weave.make(draft);
    Ok(())
}

/// The lines of a record: from the end of its first one to that of the last one before `:END:`.
fn inside(text: &str, record: &Range<usize>) -> Range<usize> {
    let lines = &text[record.clone()];
    let end = |at: Option<usize>| record.start + at.unwrap_or(lines.len());
    end(lines.find('\n'))..end(lines.rfind('\n'))
}

/// Every line of the records as it stands, also what Tine doesn't understand (06): behind the lines of the one that stays,
/// or before them if it came from above.
fn take_records(draft: &mut Draft, goes: &Half, stays: &Found, is_from_above: bool) -> Done {
    for record in &goes.said.records {
        let Some(now) = draft.find(stays.page.id, stays.id())? else { return Ok(()) };
        let said = now.meaning();
        let Some(own) = said.records.last() else {
            carry(draft, goes.found, vec![vec![record.clone()]], stays, OwnLine::Record)?;
            continue;
        };
        let (lines, own) = (inside(goes.text, record), inside(now.block().text(), own));
        if !lines.is_empty() {
            let mut weave = Weave::into(&now);
            weave.at(if is_from_above { own.start } else { own.end }, Piece::From(goes.found, lines));
            weave.make(draft);
        }
    }
    Ok(())
}

/// The `id::` of the block that goes is kept by the one that stays, unless that has one and no link needs the other.
fn keep_id(draft: &mut Draft, goes: &Half, stays: &Half) -> Done {
    let Some(id) = goes.said.property(&PropertyName::ID) else { return Ok(()) };
    let links = |id: &Property| draft.links_to(&GivenId::of(&id.value));
    let coming = links(id);
    if let Some(own) = stays.said.property(&PropertyName::ID) {
        let (Some(coming), Some(staying)) = (coming, links(own)) else { return Err(Stop::NotHere) };
        match (coming, staying) {
            (0, _) => return Ok(()),
            (_, 0) => {}
            _ => return Err(Stop::Refused(Reason::CannotJoin(Clash::LinksToBoth))),
        }
        let Some(now) = draft.find(stays.found.page.id, stays.found.id())? else { return Ok(()) };
        draft.patch(&now, set_property(now.block(), now.kind(), &PropertyName::ID, None));
    }
    carry_properties(draft, goes, std::iter::once(id), stays.found)?;
    if let Some(links) = coming.filter(|n| *n > 0) {
        draft.told.push(Told::LinksLeadTo { block: stays.found.id(), links });
    }
    Ok(())
}

/// What stood under either stands under the one that stays, in the order of the page; each keeps what stands under it. Nothing
/// is left to the rule that lifts who stands too deep (R6): that one knows no parents.
fn take_children(draft: &mut Draft, stays: &Found, goes: &Found) -> Done {
    let page = stays.page.id;
    let (is_one_page, under_it) = (goes.page.id == page, goes.position + 1..goes.page.end_of(goes.position));
    if is_one_page && under_it.contains(&stays.position) {
        // it takes the place of the one that goes
        let place = Place { page, under: goes.parent(), after: Some(goes.id()) };
        draft.make(Change::Move { page, roots: vec![stays.id()], place });
    }
    let mut children = goes.children();
    children.retain(|c| *c != stays.id());
    let Some(first) = children.first() else { return Ok(()) };
    if stays.is_head() {
        let place = Place { page, under: None, after: None };
        draft.make(Change::Move { page: goes.page.id, roots: children, place });
        return Ok(());
    }
    let first = goes.page.position(*first);
    let is_before = |own: &BlockId| !is_one_page || stays.page.position(*own) < first;
    let place = Place { page, under: Some(stays.id()), after: stays.children().into_iter().rfind(is_before) };
    draft.make(Change::Move { page: goes.page.id, roots: children, place });
    draft.unfold(page, Some(stays.id()))
}

enum Piece<'a> {
    From(&'a Found, Range<usize>),
    New(&'static str),
}

/// Pieces put between the letters of a block.
struct Weave<'a> {
    into: Spot,
    letters: Vec<(usize, Piece<'a>)>,
    block: std::sync::Arc<rules::Block>,
}

impl<'a> Weave<'a> {
    fn into(found: &Found) -> Self {
        let into = Spot { page: found.page.id, block: found.id(), behind: None };
        Weave { into, letters: vec![], block: found.block().clone() }
    }
    /// Behind what was put there already.
    fn at(&mut self, at: usize, piece: Piece<'a>) {
        self.letters.push((at, piece));
    }

    fn make(mut self, draft: &mut Draft) {
        self.letters.sort_by_key(|(at, _)| *at);
        let mut last = None;
        let mut behind = None;
        for (at, piece) in self.letters {
            if last != Some(at) {
                behind = self.block.behind(at);
                last = Some(at);
            }
            let to = Spot { behind, ..self.into };
            match piece {
                Piece::New("") => {}
                Piece::New(text) => {
                    let run = draft.stamps.take(text.len());
                    draft.make(Change::Type { spot: to, first: run.first, text: text.to_owned() });
                    behind = Some(run.last());
                }
                Piece::From(found, part) => {
                    let letters = found.letters(part);
                    behind = letters.runs.last().map_or(behind, |r| Some(r.last()));
                    draft.make(Change::Take { letters, to });
                }
            }
        }
    }
}
