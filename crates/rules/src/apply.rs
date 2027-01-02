use crate::block::{Anchor, Found, Loose};
use crate::{
    Block, BlockId, Change, Edit, Fresh, Kind, Letters, Page, PageId, Pages, Place, Run, Seat, Spot, Stamp, Stand,
    Standing,
};
use std::sync::Arc;

/// Makes the edit. It never fails and never asks: what an edit names and nobody knows stays without effect (R7), and so
/// does what concerns a page that is not among these; a block that moves to such a page is gone from here.
/// On pages that are held in pieces it is right as far as `watched` says so.
pub fn apply(pages: &Pages, edit: &Edit) -> Pages {
    crate::watched(|| apply_here(pages, edit)).0
}
fn apply_here(before: &Pages, edit: &Edit) -> Pages {
    let mut pages = before.clone();
    let mut left = &edit.0[..];
    while let [change, behind @ ..] = left {
        let many = type_many(&mut pages, left);
        if many > 0 {
            left = &left[many..];
            continue;
        }
        left = behind;
        match change {
            Change::Type { spot, first, text } => type_letters(&mut pages, *spot, *first, text),
            Change::Erase { letters } => each(&mut pages, letters, Block::erase),
            Change::Hide { letters } => each(&mut pages, letters, Block::hide),
            Change::Show { letters } => each(&mut pages, letters, Block::show),
            Change::Take { letters, to } => take(&mut pages, letters, *to),
            Change::Put { place, blocks } => put(&mut pages, *place, blocks),
            Change::Move { page, roots, place } => move_blocks(&mut pages, *page, roots, *place),
            Change::Remove { page, blocks } => stand_as(&mut pages, *page, blocks, Standing::Removed),
            Change::Wake { page, blocks, letters } => {
                stand_as(&mut pages, *page, blocks, Standing::Here);
                letters.iter().for_each(|l| each(&mut pages, l, Block::wake));
            }
            Change::Lead { page, stamps, to } => {
                if let Some(page) = pages.change(*page) {
                    page.add_lead(*stamps, *to);
                }
            }
            Change::File { page, file } => {
                if let Some(page) = pages.change(*page) {
                    page.will_be = page.kind();
                    page.file.clone_from(file);
                }
            }
            Change::Name { page, name } => {
                if let Some(page) = pages.change(*page) {
                    page.name.clone_from(name);
                }
            }
        }
    }
    pages.recut(before);
    pages
}

impl Block {
    /// What this change makes of the block by itself, wherever it stands on that page: for whoever works out a block's letters and
    /// has no pages to change.
    pub fn changed(self: &Arc<Self>, page: PageId, change: Change) -> Arc<Block> {
        let head = || Arc::new(Block::new(BlockId(Stamp::new(0, 0)), 0, String::new(), Stamp::new(0, 0)));
        let row = if self.is_head() { vec![self.clone()] } else { vec![head(), self.clone()] };
        let mut pages = Pages::default();
        pages.put(Arc::new(Page::of(page, String::new(), Kind::Markdown, row)));
        let after = apply(&pages, &Edit(vec![change]));
        let mut block = after.get(page).and_then(|p| p.row().last()).expect("it was put there").clone();
        if block.depth != self.depth {
            Arc::make_mut(&mut block).depth = self.depth; // it stood alone there
        }
        block
    }
}

/// Texts that are typed one after the other into one block, as when each line of a long code goes further in: with one way
/// through the block for all. Returns how many of the changes it has made; the next needs more than that.
fn type_many(pages: &mut Pages, changes: &[Change]) -> usize {
    let typed = |change: &Change| match change {
        Change::Type { spot, text, .. } if !text.is_empty() => Some((spot.page, spot.block)),
        _ => None,
    };
    let Some(seat) = changes.first().and_then(typed) else { return 0 };
    let many = changes.iter().take_while(|c| typed(c) == Some(seat)).count();
    if many < 2 {
        return 0;
    }
    let Some((page, position)) = pages.block(seat.0, seat.1).map(|(page, position)| (page.id, position)) else {
        return 0;
    };
    let text = |change| match change {
        &Change::Type { spot, first, ref text } => Some((spot.behind, first, text.as_str())),
        _ => None,
    };
    let texts: Vec<_> = changes[..many].iter().filter_map(text).collect();
    pages.change(page).expect("just found").change(position).put_all(&texts)
}

fn type_letters(pages: &mut Pages, spot: Spot, first: Stamp, text: &str) {
    if text.is_empty() {
        return;
    }
    if pages.stand(spot) == Stand::Never {
        let Some(page) = pages.change(spot.page) else { return };
        page.insert(1, vec![Arc::new(Block::new(spot.block, 0, String::new(), first))]); // R5
    }
    let Stand::At { page, position, .. } = pages.stand(spot) else { return };
    let anchor = anchor(pages, spot, page, position);
    let mut way = way(pages, spot);
    let there = pages.change(page).expect("just found");
    let block = there.change(position);
    block.put(anchor, vec![Loose::new(first, text)]);
    let id = block.id;
    if !block.is_here() {
        block.standing = Standing::Here; // R5
        if there.is_at_a_gap(position) {
            crate::beyond::misses();
        }
        there.settle();
    }
    // Whoever has not heard of all joins and splits names the new letters by one of the blocks on the way.
    let Some(behind) = spot.behind else { return };
    way.push(Seat { page, block: id });
    way.dedup();
    for two in way.windows(2) {
        let on_the_way = pages.change(two[0].page).expect("just found");
        let position = on_the_way.remembered_position(two[0].block).expect("just found");
        on_the_way.change(position).mark(behind, Run::new(first, text.len() as u32), two[1]);
    }
}

/// The blocks through which a letter is followed, from the one in which it was seen.
fn way(pages: &Pages, spot: Spot) -> Vec<Seat> {
    let mut way = Vec::new();
    let mut stand = pages.find(spot.page, spot.block);
    if stand == Stand::Never {
        // it was made elsewhere than wished
        let lead = pages.get(spot.page).and_then(|p| p.lead(spot.block.0));
        stand = lead.map_or(stand, |to| pages.stand(to));
    }
    while let Stand::At { page, position, .. } = stand {
        let block = &pages.get(page).expect("just found").row()[position];
        way.push(Seat { page, block: block.id });
        match spot.behind.and_then(|letter| block.find(letter)) {
            Some(Found::Taken(to)) => stand = pages.find(to.page, to.block),
            _ => break,
        }
    }
    way
}

/// The spot as a point of the block it was found to be in.
fn anchor(pages: &Pages, spot: Spot, page: PageId, position: usize) -> Anchor {
    let block = &pages.get(page).expect("just found").row()[position];
    match spot.behind {
        Some(letter) if block.place_of(letter).is_some() => Anchor::Behind(letter),
        None if block.id == spot.block => Anchor::Start,
        _ => match pages.get(spot.page).and_then(|p| p.lead(spot.block.0).or_else(|| p.lead(spot.behind?))) {
            Some(to) => anchor(pages, to, page, position),
            None => Anchor::End,
        },
    }
}

fn each(pages: &mut Pages, letters: &Letters, what: fn(&mut Block, &[Run])) {
    for there in pages.letters(letters) {
        let page = pages.change(there.page).expect("just found");
        let position = page.remembered_position(there.block).expect("just found");
        what(page.change(position), &there.runs);
    }
}

fn take(pages: &mut Pages, letters: &Letters, to: Spot) {
    let Stand::At { page, position, .. } = pages.stand(to) else { return };
    if to.behind.is_some_and(|b| letters.runs.iter().any(|r| r.holds(b))) {
        return;
    }
    let anchor = anchor(pages, to, page, position);
    let target = Seat { page, block: pages.get(page).expect("just found").row()[position].id };
    let mut loose = Vec::new();
    for there in pages.letters(letters) {
        let from = pages.change(there.page).expect("just found");
        let position = from.remembered_position(there.block).expect("just found");
        loose.extend(from.change(position).take(&there.runs, target));
    }
    pages.change(page).expect("just found").change(position).put(anchor, loose);
}

/// A block that is remembered as removed is put as it was, with its letters.
fn put(pages: &mut Pages, place: Place, blocks: &[Fresh]) {
    let Some(page) = pages.change(place.page) else { return };
    let mut coming = Vec::new();
    for fresh in blocks {
        let mut block = match page.remembered_position(fresh.id) {
            None => Arc::new(Block::new(fresh.id, 0, fresh.text.clone(), fresh.first)),
            Some(i) if page.row()[i].standing == Standing::Removed => page.pick(i),
            Some(_) => continue,
        };
        let here = Arc::make_mut(&mut block);
        (here.standing, here.depth) = (Standing::Here, fresh.depth);
        coming.push(block);
    }
    let Some((at, depth)) = page.find_place(place) else { return };
    for block in &mut coming {
        Arc::make_mut(block).depth += depth;
    }
    page.insert(at, coming);
    page.settle();
}

fn move_blocks(pages: &mut Pages, seen: PageId, roots: &[BlockId], place: Place) {
    let inside = |pages: &Pages, root: BlockId| {
        let Some((page, position)) = pages.remembered_block(seen, root) else { return false };
        let part = &page.row()[position..page.end_of(position)];
        page.id == place.page && part.iter().any(|b| Some(b.id) == place.under || Some(b.id) == place.after)
    };
    if roots.iter().any(|r| inside(pages, *r)) {
        return; // R6
    }
    let mut place = place;
    for root in roots {
        let Some((from, position)) = pages.remembered_block(seen, *root).map(|(p, i)| (p.id, i)) else { continue };
        let leaves = (from != place.page).then_some(place.page);
        let mut part = pages.change(from).expect("just found").take_out(position, leaves);
        let Some(page) = pages.change(place.page) else {
            pages.change(from).expect("just found").settle();
            continue; // gone to a page that is not among these
        };
        page.forget_marks(&part);
        let Some((at, depth)) = page.find_place(place) else {
            pages.change(from).expect("just found").settle();
            continue;
        };
        let old = part[0].depth;
        for block in &mut part {
            let new = (block.depth + depth).saturating_sub(old);
            if block.depth != new {
                Arc::make_mut(block).depth = new;
            }
        }
        page.insert(at, part);
        page.settle();
        if leaves.is_some() {
            pages.change(from).expect("just found").settle();
        }
        place.after = Some(*root);
    }
}

fn stand_as(pages: &mut Pages, seen: PageId, blocks: &[BlockId], standing: Standing) {
    let mut changed = Vec::new();
    for stand in pages.find_all(seen, blocks) {
        let Stand::At { page, position, .. } = stand else { continue };
        if position > 0 {
            let there = pages.change(page).expect("just found");
            there.change(position).standing = standing;
            changed.push((page, position));
        }
    }
    if changed.iter().any(|(page, at)| pages.get(*page).is_some_and(|p| p.is_at_a_gap(*at))) {
        crate::beyond::misses();
    }
    changed.dedup_by_key(|(page, _)| *page);
    for (page, _) in changed {
        pages.change(page).expect("just found").settle();
    }
}
