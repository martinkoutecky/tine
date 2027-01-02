//! Where an act leaves the cursor and the selection, and what the user sees of an Undo (C14).
use crate::near::Near;
use crate::rows::above;
use crate::{Selected, Shown, Undone};
use acts::{Accepted, Cursor as Left, News, OfCore, What};
use page::meaning;
use rules::{BlockId, Change, Edit, PageId, Spot, Stand};
use std::collections::{HashMap, HashSet};

/// A block that an Undo or a Redo of this window has changed, and where it is or was. `None`: the page itself.
type Touched = (PageId, Option<BlockId>);

/// What it changed, and the pages on which some of that was in sight before.
pub(crate) struct UndoneBy {
    touched: Vec<Touched>,
    seen: HashSet<PageId>,
    /// The rows of them that are drawn before it.
    stood: HashMap<Touched, (u32, BlockId)>,
    pub(crate) is_late: bool,
    /// Where it leaves the cursor or the selection, if no section could show that yet.
    pub(crate) left: Option<Left>,
}

/// An Undo of which something is not shown yet. An entry of the references, or of a query, that has gone and comes back is
/// drawn once their answer is here, and that is made from the text, so it comes later.
pub(crate) struct Awaited {
    by: UndoneBy,
    /// The last wish and the cursor by then: if they are others, the user has gone on.
    since: (u64, Option<(u32, Spot)>),
    answers_stand: bool,
}

impl Near {
    /// By an act on what is not shown it stays where it is, and the answer is that page (C14). `stood`: the page of the cursor's block
    /// before the act; `on`: the page with the blocks of the act.
    pub(crate) fn leaves_cursor(
        &mut self,
        left: Left,
        stood: Option<PageId>,
        on: Option<PageId>,
        shown: &mut Shown,
    ) -> Option<PageId> {
        match left {
            Left::Stays => self.goes_along(stood),
            Left::Selects { page, blocks } => {
                self.follow_roots();
                let page = on.or_else(|| self.held.shown.get(page).map(|p| p.id));
                let Some(section) = page.and_then(|page| self.section_to_select(page, &blocks)) else {
                    return page;
                };
                self.cursor = None;
                self.chosen_in.extend(blocks.first().map(|b| (*b, section)));
                let page = page.expect("the section shows it");
                self.was = Left::Selects { page, blocks: blocks.clone() };
                shown.selected = Some(Selected { section, blocks });
            }
            Left::At(spot) => {
                let spot = self.in_empty_row(spot).unwrap_or(spot);
                self.follow_roots();
                let here = self.cursor.map(|c| c.section).filter(|n| self.can_show(*n, spot));
                // The act has taken all that the cursor's place showed: then there is no cursor. A letter typed in the
                // struck row would bring its block back without what stood under it, and in another place nobody looks.
                if here.is_none() && self.cursor.is_some_and(|c| !self.is_here(c.spot)) {
                    self.cursor = None;
                    return None;
                }
                let Some(section) = here.or_else(|| self.section_for(spot)) else {
                    return Some(spot.page);
                };
                if self.is_in_box_of(&[section], (spot.page, Some(spot.block))) && !self.has_row(section, spot.block) {
                    return None; // it is seen there; as a row it would stand under the table a second time
                }
                self.set_cursor(section, spot.block, spot);
                self.cursor.iter_mut().for_each(|c| c.came.wrote = true);
            }
        }
        None
    }

    fn has_row(&self, section: u32, block: BlockId) -> bool {
        self.sections.get(&section).is_some_and(|s| s.lines.iter().any(|l| (l.section, l.block) == (section, block)))
    }
    /// Does a block that stands over it, and is a row somewhere, show it in its table or grid?
    fn is_in_box(&self, touched: Touched) -> bool {
        let stand: Vec<u32> = self.sections.iter().filter(|(_, s)| s.stands).map(|(n, _)| *n).collect();
        self.is_in_box_of(&stand, touched)
    }
    /// The same, if that is a row of these sections.
    fn is_in_box_of(&self, sections: &[u32], (page, block): Touched) -> bool {
        let Some((page, at)) = block.and_then(|b| self.held.shown.remembered_block(page, b)) else { return false };
        let shows = |b: BlockId| self.is_box(b) && sections.iter().any(|n| self.has_row(*n, b));
        above(page, at).into_iter().any(shows)
    }

    /// The page on which an act has left something is told if the act has changed something there, and nothing of that was in
    /// sight: who cuts an entry of the references sees it go. To be asked before that is drawn.
    pub(crate) fn tells_unseen(&self, left_on: Option<PageId>, edit: &Edit, shown: &mut Shown) {
        let Some(page) = left_on else { return };
        let there: Vec<Touched> = touched(edit).into_iter().filter(|t| t.0 == page).collect();
        if !there.is_empty() && !self.in_sight().keys().any(|seen| there.contains(seen)) {
            shown.elsewhere.push(page);
            shown.changed_there.extend(there);
        }
    }

    /// The one in which these blocks were selected when an act was done on them, else that in which the act was done: the user
    /// looks there, and in no other place that shows them may a key find them selected. Else any that shows them.
    fn section_to_select(&self, page: PageId, blocks: &[BlockId]) -> Option<u32> {
        let spot = |block: &BlockId| Spot { page, block: *block, behind: None };
        let shows = |n: &u32| {
            self.sections.get(n).is_some_and(|s| s.stands) && blocks.iter().any(|b| self.row_of(*n, spot(b)).is_some())
        };
        let chosen = blocks.first().and_then(|b| self.chosen_in.get(b)).copied();
        chosen
            .into_iter()
            .chain(self.acted_in)
            .find(shows)
            .or_else(|| blocks.iter().find_map(|b| self.section_for(spot(b))))
    }

    /// One in which a spot can be seen, rather not in an embed.
    pub(crate) fn section_for(&self, spot: Spot) -> Option<u32> {
        let shows = |n: &u32| self.sections[n].stands && self.can_show(*n, spot);
        self.sections.keys().copied().filter(shows).min_by_key(|n| (self.sections[n].holder.is_some(), *n))
    }

    fn is_here(&self, spot: Spot) -> bool {
        let Stand::At { page, position, .. } = self.held.shown.stand(spot) else { return false };
        self.held.shown.get(page).is_some_and(|p| p.row()[position].is_here())
    }

    /// The start of a page that has no block (any more) is its empty row (W7).
    fn in_empty_row(&mut self, spot: Spot) -> Option<Spot> {
        let page = self.held.shown.get(spot.page)?;
        if spot.behind.is_some() || spot.block != page.head().id || page.blocks().next().is_some() {
            return None;
        }
        Some(Spot { block: self.empty_row(spot.page)?, ..spot })
    }

    /// An act of this window has taken the cursor's block to another page: if that is on the screen, the cursor goes along
    /// (W5), but not out of a composition (W4).
    fn goes_along(&mut self, stood: Option<PageId>) {
        let Some(cursor) = self.cursor.filter(|_| self.composing.is_none()) else { return };
        let Some(page) = self.cursor_page().filter(|p| stood.is_some_and(|s| s != *p)) else { return };
        self.follow_roots();
        let spot = Spot { page, ..cursor.spot };
        let here = Some(cursor.section).filter(|n| self.can_show(*n, spot));
        if let Some(section) = here.or_else(|| self.section_for(spot)) {
            self.set_cursor(section, cursor.row, spot);
        }
    }

    /// The embeds under this row were folded with the cursor in them: it goes into the row that is left.
    pub(crate) fn comes_out(&mut self, section: u32, block: BlockId) {
        let row = self.sections.get(&section).map(|s| (section, Spot { page: s.page, block, behind: None }));
        if let Some((section, spot)) = self.first_row(section, block, true).or(row) {
            self.set_cursor(section, spot.block, spot);
        }
    }

    /// The same if an Undo or a Redo has folded them.
    pub(crate) fn leaves_folded(&mut self, UndoneBy { touched, .. }: &UndoneBy) {
        let Some(cursor) = self.cursor else { return };
        let around = self.way_out(cursor.section).filter_map(|(n, block)| Some((n, self.sections[&n].page, block?)));
        let folded = around.filter(|(_, page, b)| touched.contains(&(*page, Some(*b))) && self.is_folded(*page, *b));
        if let Some((section, _, block)) = folded.last() {
            self.comes_out(section, block);
        }
    }
    fn is_folded(&self, page: PageId, block: BlockId) -> bool {
        let found = self.held.shown.remembered_block(page, block);
        found.is_some_and(|(p, at)| meaning(&p.row()[at], p.kind()).folded())
    }

    /// An Undo brings the cursor to a block, but it was in what that block embeds: it goes back there, or what is written next
    /// would stand before the text that names the embed.
    pub(crate) fn goes_back_inside(&mut self, Spot { page, block, behind }: Spot) {
        let was = self.inside.get(&block).copied().filter(|_| behind.is_none() && !self.is_folded(page, block));
        match was {
            Some((Some(section), spot)) if self.stands_in_row(section, block) && self.can_show(section, spot) => {
                self.set_cursor(section, spot.block, spot);
            }
            Some((None, spot)) => self.comes_back = Some((block, spot)), // what it embeds is still to be made, and its page to come
            _ => {}
        }
    }
    /// Where a cursor in this row belongs when what the row embeds is seen: where an Undo brings it back to, or at the beginning
    /// of what stands in the place of the row's text.
    pub(crate) fn seen_inside(&self, cursor: crate::cursor::Cursor) -> Option<(u32, Spot)> {
        let back = self.comes_back.filter(|(block, _)| *block == cursor.row).and_then(|(block, spot)| {
            let mut all = self.sections.keys().copied();
            Some((all.find(|n| self.stands_in_row(*n, block) && self.row_of(*n, spot).is_some())?, spot))
        });
        back.or_else(|| self.first_row(cursor.section, cursor.row, cursor.spot.behind.is_some()))
    }

    /// To be asked before the news is heard.
    pub(crate) fn undone_by(&self, news: &News) -> Option<UndoneBy> {
        let News::Accepted(Accepted { answers, edit, .. }) = news else { return None };
        let number = self.my_number(*answers)?;
        let wish = &self.held.unanswered().find(|s| s.number == number)?.wish;
        if !matches!(wish.what, What::OfCore(OfCore::Undo(_)) | What::OfCore(OfCore::Redo(_))) {
            return None;
        }
        let touched = touched(edit);
        let sight = self.in_sight();
        let is_seen = |t: &&Touched| sight.contains_key(t) || self.is_in_box(**t);
        let seen = touched.iter().filter(is_seen).map(|t| t.0).collect();
        let stood = touched.iter().filter_map(|t| Some((*t, (*sight.get(t)?, t.1?)))).collect();
        let is_late = self.held.has_gone_on_since(number);
        let mut undone = UndoneBy { touched, seen, stood, is_late, left: None };
        // what is told of one that is still awaited is told with this one
        if let Some(before) = &self.awaited {
            undone.touched.extend(before.by.touched.iter().copied());
            undone.seen.extend(before.by.seen.iter().copied());
            undone.stood.extend(before.by.stood.iter().map(|(t, row)| (*t, *row)));
        }
        Some(undone)
    }

    /// To be asked when all is drawn: what has changed is brought to the eye, and a page of which nothing was or is in sight
    /// is told, once the answers can't bring it any more.
    pub(crate) fn shows_undone(&mut self, by: UndoneBy, answers_stand: bool, mut shown: Shown) -> Shown {
        let sight = self.in_sight();
        let UndoneBy { touched, seen, stood, is_late, .. } = &by;
        let is_late = *is_late;
        let mut told = seen.clone();
        let in_table = touched.iter().filter(|t| self.is_in_box(**t)).map(|t| t.0).collect::<Vec<_>>();
        let is_in_box = !in_table.is_empty();
        told.extend(touched.iter().filter(|t| sight.contains_key(t)).map(|t| t.0).chain(in_table));
        let unseen: Vec<PageId> = touched.iter().map(|t| t.0).filter(|page| told.insert(*page)).collect();
        if !unseen.is_empty() && !answers_stand {
            let since = (self.last_number(), self.cursor.map(|c| (c.section, c.spot)));
            self.awaited = Some(Awaited { by, since, answers_stand: false });
            (shown.asks_answers, shown.waits) = (true, self.waits());
            shown.elsewhere.clear();
            return shown;
        }
        shown.changed_there = touched.iter().filter(|t| unseen.contains(&t.0)).copied().collect();
        shown.elsewhere = unseen;
        let cursor = self.cursor.map(|c| (c.section, c.row));
        let lines = self.sections.values().filter(|s| s.holder.is_none()).flat_map(|s| &s.lines);
        let places: HashMap<_, _> = lines.enumerate().map(|(at, l)| ((l.section, l.block), at)).collect();
        let here = cursor.and_then(|c| places.get(&c));
        let mut rows: Vec<_> = touched.iter().filter_map(|t| Some((*sight.get(t)?, t.1?))).collect();
        let mut listed = HashSet::new();
        rows.retain(|row| listed.insert(*row));
        rows.sort_by_key(|row| here.zip(places.get(row)).map(|(here, at)| here.abs_diff(*at)));
        let is_touched = |c: &(u32, BlockId)| touched.iter().any(|t| t.1 == Some(c.1));
        if cursor.as_ref().is_some_and(is_touched) {
            rows.clear();
        }
        let first = rows.first().copied();
        let goal =
            cursor.filter(is_touched).or(first).or_else(|| cursor.filter(|_| shown.elsewhere.is_empty() && !is_in_box));
        let gone: Vec<_> = stood.iter().filter(|(t, _)| !sight.contains_key(t)).map(|(_, row)| *row).collect();
        let mut named = HashSet::new();
        let in_outline = touched.iter().filter(|t| !self.is_in_box(**t) && sight.contains_key(&(t.0, None)));
        let pages = in_outline.map(|t| t.0).filter(|page| named.insert(*page)).collect();
        shown.undone = goal.map(|(section, block)| Undone { section, block, is_late, rows, gone, pages });
        shown
    }

    /// All answers that are drawn know of what `Shown::asks_answers` was said for. What they show may still wait for its page.
    pub fn answers_stand(&mut self) -> Shown {
        self.awaited.iter_mut().for_each(|a| a.answers_stand = true);
        let mut shown = Shown::default();
        let undone = self.comes_back(&mut shown);
        let shown = self.draw(shown);
        match undone {
            Some(undone) => self.shows_undone(undone, true, shown),
            None => shown,
        }
    }

    /// The Undo that was awaited, if nothing of it can come any more: cursor or selection go there, unless the user has gone on.
    pub(crate) fn comes_back(&mut self, shown: &mut Shown) -> Option<UndoneBy> {
        self.awaited.as_ref().filter(|a| !self.is_coming(a))?;
        let Awaited { mut by, since, .. } = self.awaited.take()?;
        by.is_late |= since != (self.last_number(), self.cursor.map(|c| (c.section, c.spot)));
        if let Some(left) = by.left.take().filter(|_| !by.is_late) {
            self.leaves_cursor(left, None, None, shown);
        }
        Some(by)
    }

    /// Something of it may still come: an answer, or a page that one shows.
    fn is_coming(&self, a: &Awaited) -> bool {
        let mut pages = self.sections.values().map(|s| s.page).filter(|p| self.held.shown.get(*p).is_none());
        !a.answers_stand || pages.any(|page| a.by.touched.iter().any(|t| t.0 == page))
    }

    /// Keys wait for what only the core can do, and for the place to which an Undo leads.
    pub fn waits(&self) -> bool {
        let leads = |a: &Awaited| !a.by.is_late && a.by.left.is_some() && self.is_coming(a);
        self.held.waits() || self.awaited.as_ref().is_some_and(leads)
    }

    /// The user waits no longer: what still comes changes the text, and neither his cursor nor what he sees.
    pub fn waits_no_longer(&mut self) -> Shown {
        self.held.all_go_on();
        self.awaited.iter_mut().for_each(|a| a.by.is_late = true);
        self.draw(Shown::default())
    }

    /// All that is drawn, and in which section: rather where the user is or was last, and rather not in an embed.
    fn in_sight(&self) -> HashMap<Touched, u32> {
        let here = self.cursor.map(|c| c.section).or(self.acted_in);
        let stand = self.sections.iter().filter(|(_, s)| s.stands);
        let pages: HashMap<u32, PageId> = stand.map(|(n, s)| (*n, s.page)).collect();
        // the rows of an embed are among those of the section it stands in
        let mut rows: Vec<(u32, PageId, BlockId)> = self
            .sections
            .values()
            .flat_map(|s| &s.lines)
            .filter_map(|l| Some((l.section, *pages.get(&l.section)?, l.block)))
            .collect();
        rows.sort_by_key(|(n, ..)| (Some(*n) != here, self.sections[n].holder.is_some(), *n));
        let mut all = HashMap::new();
        for (section, page) in pages {
            all.entry((page, None)).or_insert(section);
        }
        for (section, page, block) in rows {
            all.entry((page, Some(block))).or_insert(section);
        }
        all
    }
}

/// Where the first blocks are that this puts, moves, removes or brings back.
pub(crate) fn page_with_blocks(edit: &Edit) -> Option<PageId> {
    edit.0.iter().find_map(|change| match change {
        Change::Put { place, .. } | Change::Move { place, .. } => Some(place.page),
        Change::Remove { page, .. } | Change::Wake { page, .. } => Some(*page),
        _ => None,
    })
}

/// Not where blocks only pass by: a cut that is pasted wakes them on their old page and moves them away, and its Undo moves them
/// back and removes them there. Nothing of them stood there before, nor does after it.
fn touched(edit: &Edit) -> Vec<Touched> {
    let mut all: Vec<Touched> = Vec::new();
    let mut passed: Vec<Touched> = Vec::new();
    let mut pass = |page: PageId, blocks: &[BlockId]| passed.extend(blocks.iter().map(|b| (page, Some(*b))));
    let crosses = |on: PageId, blocks: &[BlockId], others: &[Change]| {
        others.iter().any(|c| {
            matches!(c, Change::Move { page, roots, place }
            if (*page == on) != (place.page == on) && roots.iter().any(|b| blocks.contains(b)))
        })
    };
    for (i, change) in edit.0.iter().enumerate() {
        let (before, after) = edit.0.split_at(i);
        match change {
            Change::Wake { page, blocks, .. } if crosses(*page, blocks, after) => pass(*page, blocks),
            Change::Remove { page, blocks } if crosses(*page, blocks, before) => pass(*page, blocks),
            _ => {}
        }
        match change {
            Change::Type { spot, .. } => all.push((spot.page, Some(spot.block))),
            Change::Erase { letters } | Change::Hide { letters } | Change::Show { letters } => {
                all.push((letters.page, Some(letters.block)));
            }
            Change::Take { letters, to } => {
                all.extend([(letters.page, Some(letters.block)), (to.page, Some(to.block))])
            }
            Change::Put { place, blocks } => all.extend(blocks.iter().map(|b| (place.page, Some(b.id)))),
            Change::Move { page, roots, place } => {
                all.extend(roots.iter().flat_map(|b| [(*page, Some(*b)), (place.page, Some(*b))]));
            }
            Change::Remove { page, blocks } => all.extend(blocks.iter().map(|b| (*page, Some(*b)))),
            Change::Wake { page, blocks, letters } => {
                all.extend(blocks.iter().map(|b| (*page, Some(*b))));
                all.extend(letters.iter().map(|l| (l.page, Some(l.block))));
            }
            Change::File { page, .. } | Change::Name { page, .. } => all.push((*page, None)),
            Change::Lead { .. } => {}
        }
    }
    all.retain(|t| !passed.contains(t));
    all
}
