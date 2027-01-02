//! The changes that make of a page what it is to be.
use crate::join::Goal;
use crate::line::{Letter, Line, runs_of, text_of};
use crate::matching::common;
use crate::runs::RunSet;
use rules::{BlockId, Change, Edit, Fresh, Letters, Page, PageId, Pages, Place, Spot, Stamp, Standing, apply};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

struct Steps {
    page: PageId,
    now: Pages,
    edit: Edit,
}

/// `goals` begin with the head and name each block once.
pub(crate) fn steps(page: &Page, goals: &[Goal]) -> Edit {
    let mut pages = Pages::default();
    pages.put(Arc::new(page.clone()));
    let mut steps = Steps { page: page.id, now: pages, edit: Edit::default() };
    let here: Vec<&Line> = goals.iter().filter(|g| g.is_here).map(|g| &g.line).collect();
    let places = places(page.id, &here);
    steps.bring(&here, &places);
    steps.order(&here, &places);
    for line in &here {
        steps.write(line);
    }
    steps.edit
}

/// The place of each block under the one that is less deep, behind the last with the same parent.
fn places(page: PageId, here: &[&Line]) -> Vec<Place> {
    let mut above: Vec<BlockId> = Vec::new(); // the last block of each depth
    let mut places = vec![Place { page, under: None, after: None }];
    for line in &here[1..] {
        let depth = usize::from(line.depth).min(above.len());
        let under = depth.checked_sub(1).map(|d| above[d]);
        places.push(Place { page, under, after: above.get(depth).copied() });
        above.truncate(depth);
        above.push(line.id);
    }
    places
}

impl Steps {
    fn page(&self) -> &Page {
        self.now.get(self.page).expect("it is never taken away")
    }

    fn does(&mut self, change: Change) {
        let edit = Edit(vec![change]);
        self.now = apply(&self.now, &edit);
        self.edit.0.extend(edit.0);
    }

    /// The blocks that are to be there and no others.
    fn bring(&mut self, here: &[&Line], places: &[Place]) {
        let page = self.page;
        let is_wanted: HashSet<BlockId> = here.iter().map(|l| l.id).collect();
        let row = self.page().row();
        let known: HashSet<BlockId> = row.iter().map(|b| b.id).collect();
        let woken = row.iter().filter(|b| b.standing == Standing::Removed && is_wanted.contains(&b.id));
        let woken: Vec<BlockId> = woken.map(|b| b.id).collect();
        let gone = row.iter().filter(|b| b.is_here() && !is_wanted.contains(&b.id));
        let gone: Vec<BlockId> = gone.map(|b| b.id).collect();
        if !woken.is_empty() {
            self.does(Change::Wake { page, blocks: woken, letters: vec![] });
        }
        let on_page = RunSet::of(self.page().row().iter().flat_map(|b| b.stretches()).map(|s| s.run));
        let mut i = 1;
        while i < here.len() {
            let is_new = |l: &&&Line| !known.contains(&l.id);
            let below = |l: &&&Line| l.depth >= here[i].depth;
            let many = here[i..].iter().take_while(|l| is_new(l) && below(l)).count();
            if many > 0 {
                let fresh = |line: &&Line| Fresh { depth: line.depth - here[i].depth, ..fresh(line, &on_page) };
                let blocks = here[i..i + many].iter().map(fresh).collect();
                self.does(Change::Put { place: places[i], blocks });
            }
            i += many.max(1);
        }
        if !gone.is_empty() {
            self.does(Change::Remove { page, blocks: gone });
        }
    }

    /// Few moves: first those blocks that stand in another order, then whatever is still under another parent.
    fn order(&mut self, here: &[&Line], places: &[Place]) {
        let numbers: HashMap<BlockId, u32> = here.iter().zip(0..).map(|(l, n)| (l.id, n)).collect();
        let now: Vec<u32> = self.page().row().iter().filter(|b| b.is_here()).map(|b| numbers[&b.id]).collect();
        let wanted: Vec<u32> = (0..here.len() as u32).collect();
        let stay: HashSet<usize> = common(&now, &wanted).into_iter().flat_map(|c| c.new..c.new + c.len).collect();
        let others = (1..here.len()).filter(|i| !stay.contains(i));
        for i in others.chain(1..here.len()) {
            self.put_in_place(here[i].id, places[i]);
        }
    }

    fn put_in_place(&mut self, block: BlockId, place: Place) {
        let page = self.page();
        let position = page.position(block).expect("it was brought");
        let under = page.parent(position).map(|i| page.row()[i].id);
        let after = page.sister_above(position).map(|i| page.row()[i].id);
        if (under, after) != (place.under, place.after) {
            self.does(Change::Move { page: self.page, roots: vec![block], place });
        }
    }

    /// The letters of one block, in their order. What stands there already stays.
    fn write(&mut self, wanted: &Line) {
        let (page, block) = (self.page, wanted.id);
        let now = Line::all(self.page().block(block).expect("it was brought"));
        if now.letters == wanted.letters {
            return;
        }
        let mut place: HashMap<Stamp, usize> = now.letters.iter().zip(0..).map(|(l, i)| (l.stamp, i)).collect();
        let mut behind: Option<Stamp> = None;
        let mut reached = 0;
        for piece in self.pieces(&wanted.letters, &place) {
            let stamps = || piece.letters.iter().map(|l| l.stamp);
            let spot = Spot { page, block, behind };
            match piece.origin {
                Origin::Here if place[&piece.letters[0].stamp] >= reached => {}
                Origin::Here | Origin::Elsewhere(_) => {
                    let from = if let Origin::Elsewhere(from) = piece.origin { from } else { block };
                    let letters = Letters { page, block: from, runs: runs_of(stamps()) };
                    self.does(Change::Take { letters, to: spot });
                }
                Origin::Nowhere if piece.letters[0].stands => {
                    let text = text_of(&piece.letters);
                    self.does(Change::Type { spot, first: piece.letters[0].stamp, text });
                }
                Origin::Nowhere => continue,
            }
            behind = stamps().next_back();
            let row = Line::all(self.page().block(block).expect("it is there"));
            if !matches!(piece.origin, Origin::Here) || place[&piece.letters[0].stamp] < reached {
                place = row.letters.iter().zip(0..).map(|(l, i)| (l.stamp, i)).collect();
            }
            reached = behind.and_then(|b| place.get(&b)).map_or(0, |i| i + 1);
        }
        let stands: HashSet<Stamp> = wanted.letters.iter().filter(|l| l.stands).map(|l| l.stamp).collect();
        let now = Line::all(self.page().block(block).expect("it is there"));
        let of = |letters: Vec<Stamp>| Letters { page, block, runs: runs_of(letters) };
        let gone: Vec<Stamp> = now.letters.iter().filter(|l| l.stands).map(|l| l.stamp).collect();
        let gone: Vec<Stamp> = gone.into_iter().filter(|l| !stands.contains(l)).collect();
        let back = now.letters.iter().filter(|l| !l.stands && stands.contains(&l.stamp)).map(|l| l.stamp);
        let back: Vec<Stamp> = back.collect();
        if !gone.is_empty() {
            self.does(Change::Erase { letters: of(gone) });
        }
        if !back.is_empty() {
            self.does(Change::Wake { page, blocks: vec![], letters: vec![of(back)] });
        }
    }

    /// The letters in pieces that can be put in one go.
    fn pieces(&self, letters: &[Letter], here: &HashMap<Stamp, usize>) -> Vec<Piece> {
        let wanted: HashSet<Stamp> = letters.iter().map(|l| l.stamp).filter(|l| !here.contains_key(l)).collect();
        let mut elsewhere: HashMap<Stamp, BlockId> = HashMap::new();
        if !wanted.is_empty() {
            for line in self.page().row().iter().map(|b| Line::all(b)) {
                let there = line.letters.iter().filter(|l| wanted.contains(&l.stamp));
                elsewhere.extend(there.map(|l| (l.stamp, line.id)));
            }
        }
        let mut pieces: Vec<Piece> = Vec::new();
        for letter in letters {
            let origin = match (here.get(&letter.stamp), elsewhere.get(&letter.stamp)) {
                (Some(_), _) => Origin::Here,
                (None, Some(block)) => Origin::Elsewhere(*block),
                (None, None) => Origin::Nowhere,
            };
            let goes_on = |p: &Piece| {
                let last = p.letters[p.letters.len() - 1];
                p.origin == origin
                    && match origin {
                        Origin::Here => here[&last.stamp] + 1 == here[&letter.stamp],
                        Origin::Elsewhere(_) => true,
                        Origin::Nowhere => last.stamp.plus(1) == letter.stamp && last.stands == letter.stands,
                    }
            };
            match pieces.last_mut().filter(|p| goes_on(p)) {
                Some(piece) => piece.letters.push(*letter),
                None => pieces.push(Piece { origin, letters: vec![*letter] }),
            }
        }
        pieces
    }
}

struct Piece {
    origin: Origin,
    letters: Vec<Letter>,
}

/// Where letters are before they are put.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    Here,
    Elsewhere(BlockId),
    /// Not on the page.
    Nowhere,
}

/// A new block with its text, if nothing but new letters in a row stands in it; else they are put in afterwards.
fn fresh(line: &Line, on_page: &RunSet) -> Fresh {
    let runs = runs_of(line.letters.iter().map(|l| l.stamp));
    let (first, text) = match runs.as_slice() {
        [run] if !on_page.meets(*run) && line.letters.iter().all(|l| l.stands) => (run.first, line.text()),
        _ => (line.id.0, String::new()),
    };
    Fresh { id: line.id, depth: 0, text, first }
}
