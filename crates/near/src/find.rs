//! Find on the page (chapter 07): where words stand in what a window shows, also in folds and far off the screen. Opening
//! what is around a match is one more reason for the opening that the cursor needs too (W11).
use crate::near::Near;
use crate::rows::above;
use crate::utf16::{OnScreen, Said};
use crate::{Caret, Holding, Match, Matches, Shown};
use acts::{Replace, What};
use page::{Sight, Sought, sight};
use rules::{Block, BlockId, Page, PageId, Spot};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

/// As long as somebody seeks, and what stays open afterwards.
#[derive(Default)]
pub(crate) struct Finding {
    goes_on: bool,
    known: HashMap<BlockId, (Arc<Block>, Arc<Sight>)>,
    /// What must be seen.
    open: Vec<MustBeSeen>,
    /// The rows into which the user has gone since.
    touched: Vec<(u32, BlockId)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct MustBeSeen {
    section: u32,
    block: BlockId,
    /// Also what stands under it.
    with_all: bool,
}

impl Finding {
    /// The settings are others, and words may be seen that were not.
    pub(crate) fn forget(&mut self) {
        self.known.clear();
    }
    pub(crate) fn without(&mut self, sections: &[u32]) {
        self.open.retain(|one| !sections.contains(&one.section));
        self.touched.retain(|(section, _)| !sections.contains(section));
    }
}

impl Near {
    /// Where this stands in these sections and in the embeds and answers that are shown in them, in the order of the screen.
    /// `from`: from where on the first is wanted.
    pub fn find(&mut self, sections: &[u32], sought: &Sought, from: Option<Caret>) -> Matches {
        self.finding.goes_on = true;
        let mut under: HashMap<(u32, BlockId), Vec<u32>> = HashMap::new();
        for (number, holder) in self.holders() {
            under.entry(holder).or_default().push(number);
        }
        let known = std::mem::take(&mut self.finding.known);
        let mut finding =
            Seeker { near: self, sought, from, under, was: known, known: HashMap::new(), found: Matches::default() };
        if !sought.text.is_empty() {
            sections.iter().for_each(|section| finding.section(*section));
        }
        let Seeker { known, found, .. } = finding;
        self.finding.known = known;
        found
    }

    /// These rows are to be seen from now on: what they are folded in is open here until `end_find`. `with_all`: what stands
    /// under them too. `instead`: those of before need not be seen any more.
    pub fn show_for_find(&mut self, rows: &[Holding], with_all: bool, instead: bool) -> Shown {
        let mut open = if instead { vec![] } else { self.finding.open.clone() };
        for Holding { section, block } in rows {
            let one = MustBeSeen { section: *section, block: *block, with_all };
            if !open.contains(&one) {
                open.push(one);
            }
        }
        self.must_be_seen(open);
        self.draw(Shown::default())
    }

    /// Nobody seeks any more. All folds that were open for it shut again, but for those around the match where the user has
    /// stopped, and those around the rows into which he went.
    pub fn end_find(&mut self, stopped: Option<Holding>) -> Shown {
        let Finding { touched, open, .. } = std::mem::take(&mut self.finding);
        self.finding.open = open;
        let stay = touched.into_iter().chain(stopped.map(|h| (h.section, h.block)));
        self.must_be_seen(stay.map(|(section, block)| MustBeSeen { section, block, with_all: false }).collect());
        self.draw(Shown::default())
    }

    /// The wish that puts these words in the place of the matches; `None`: there are none. Those in which something lies
    /// that isn't seen are left out.
    pub fn replacing(&mut self, places: &[Match], text: &str) -> Option<What> {
        let letters = |place: &&Match| {
            let page = self.held.shown.get(self.sections.get(&place.section)?.page)?;
            let block = page.block(place.block)?;
            let runs = Said::of(block, page.kind()).letters(OnScreen::of(place.at)..OnScreen::of(place.to));
            self.these(Spot { page: page.id, block: block.id, behind: None }, &runs)
        };
        let parts: Vec<_> = places.iter().filter(|p| p.whole).filter_map(|p| letters(&p)).collect();
        // a row that is seen while it is changed stays open
        for place in places.iter().filter(|p| p.whole) {
            if self.drawn(place.section, place.block).is_some() {
                self.went_into(place.section, place.block);
            }
        }
        (!parts.is_empty()).then(|| What::Replace(Replace { parts, text: text.to_owned() }))
    }

    pub(crate) fn went_into(&mut self, section: u32, row: BlockId) {
        if self.finding.goes_on && !self.finding.touched.contains(&(section, row)) {
            self.finding.touched.push((section, row));
        }
    }

    /// The user folds these himself: nothing under them has to be seen any more.
    pub(crate) fn folded_by_hand(&mut self, page: PageId, shut: BlockId) {
        let Some(page) = self.held.shown.get(page).cloned() else { return };
        let mut open = self.finding.open.clone();
        open.retain(|one| {
            let holds = |(number, row): (u32, BlockId)| {
                self.sections.get(&number).is_some_and(|s| s.page == page.id)
                    && (row == shut || page.remembered_position(row).is_some_and(|at| above(&page, at).contains(&shut)))
            };
            !self.way_of(one.section, one.block).into_iter().any(holds)
        });
        self.must_be_seen(open);
    }

    /// Only sections in which a fold opens or shuts by it are made again: the next match mostly stands where all is open.
    fn must_be_seen(&mut self, open: Vec<MustBeSeen>) {
        let before = std::mem::replace(&mut self.finding.open, open);
        let now = &self.finding.open;
        let others = before.iter().filter(|b| !now.contains(b)).chain(now.iter().filter(|n| !before.contains(n)));
        let around: BTreeSet<u32> = others.flat_map(|one| self.way_out(one.section).map(|(n, _)| n)).collect();
        let opened = |near: &Near| around.iter().map(|n| near.unfolded_for_find(*n)).collect::<Vec<_>>();
        let is = opened(self);
        let now = std::mem::replace(&mut self.finding.open, before);
        let was = opened(self);
        self.finding.open = now;
        for ((section, was), is) in around.into_iter().zip(was).zip(is) {
            if was != is {
                self.anew(section);
            }
        }
    }

    /// What is open for it and would be folded else.
    fn unfolded_for_find(&self, number: u32) -> HashSet<BlockId> {
        let Some(section) = self.sections.get(&number) else { return HashSet::new() };
        let Some(page) = self.held.shown.get(section.page) else { return HashSet::new() };
        let is_folded = |block: &BlockId| {
            let says = || {
                (section.look.keeps_fold || section.look.root != Some(*block))
                    && self.sayings.last(*block).is_none_or(|s| s.folded)
            };
            section.look.folds.get(block).copied().unwrap_or_else(says)
        };
        self.opened_for_find(number, page).into_iter().filter(is_folded).collect()
    }

    /// What is open in this section, whatever it says of itself, so that all is seen that has to be.
    pub(crate) fn opened_for_find(&self, number: u32, page: &Page) -> HashSet<BlockId> {
        let mut open = HashSet::new();
        for one in &self.finding.open {
            let Some(row) = self.way_of(one.section, one.block).into_iter().find(|(n, _)| *n == number).map(|w| w.1)
            else {
                continue;
            };
            open.extend(page.remembered_position(row).map(|at| above(page, at)).unwrap_or_default());
            let is_first = number != one.section && self.hides(number, one.section, one.block).is_none();
            if number != one.section && !is_first || one.with_all && number == one.section {
                open.insert(row);
            }
        }
        open
    }
}

/// One search through what is shown.
struct Seeker<'a> {
    near: &'a Near,
    sought: &'a Sought,
    from: Option<Caret>,
    under: HashMap<(u32, BlockId), Vec<u32>>,
    was: HashMap<BlockId, (Arc<Block>, Arc<Sight>)>,
    known: HashMap<BlockId, (Arc<Block>, Arc<Sight>)>,
    found: Matches,
}

impl Seeker<'_> {
    fn section(&mut self, number: u32) {
        let Some(section) = self.near.sections.get(&number) else { return };
        let Some(page) = self.near.held.shown.get(section.page) else { return };
        let Some(part) = section.look.part(page) else { return };
        for block in page.row()[part].iter().filter(|b| b.is_here()) {
            self.row(number, block, page);
        }
    }

    fn row(&mut self, section: u32, block: &Arc<Block>, page: &Page) {
        let composing = self.near.composing.as_ref().filter(|c| (c.section, c.said.block.id) == (section, block.id));
        let block = composing.map_or(block, |c| &c.said.block);
        let sight = self.sight(block, page);
        let accents = self.near.held.settings.accents_count;
        let places = sight.places(self.sought, accents);
        let under = self.under.get(&(section, block.id)).cloned().unwrap_or_default();
        let count = self.found.places.len();
        if !places.is_empty() {
            let said = composing.map(|c| c.said.clone());
            let said =
                said.or_else(|| self.near.sayings.last(block.id).filter(|s| Arc::ptr_eq(&s.block, block)).cloned());
            let said = said.unwrap_or_else(|| Arc::new(Said::of(block, page.kind())));
            self.found.places.extend(places.into_iter().map(|p| Match {
                section,
                block: block.id,
                at: said.on_screen(p.part.start).units(),
                to: said.on_screen(p.part.end).units(),
                whole: p.whole,
            }));
        }
        if let Some(from) = self.from.filter(|f| (f.section, f.block) == (section, block.id)) {
            let before = self.found.places[count..].iter().filter(|p| p.to <= from.at).count();
            self.found.first = count + before;
        }
        let (told, embedded): (Vec<u32>, Vec<u32>) = under.into_iter().partition(|n| self.near.is_put_there(*n));
        let here = Holding { section, block: block.id };
        if embedded.len() < sight.embeds && !self.near.has_ended(section, block.id) {
            self.found.embeds.push(here);
        }
        if sight.asks && told.is_empty() {
            self.found.answers.push(here);
        }
        embedded.into_iter().chain(told).for_each(|n| self.section(n));
    }

    fn sight(&mut self, block: &Arc<Block>, page: &Page) -> Arc<Sight> {
        let known = self.known.get(&block.id).or_else(|| self.was.get(&block.id));
        let sight = match known.filter(|k| Arc::ptr_eq(&k.0, block)) {
            Some((_, sight)) => sight.clone(),
            None => {
                let settings = &self.near.held.settings;
                Arc::new(sight(block, page.kind(), &settings.macros, settings.accents_count))
            }
        };
        self.known.insert(block.id, (block.clone(), sight.clone()));
        sight
    }
}
