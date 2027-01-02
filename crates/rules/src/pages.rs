use crate::block::Found;
use crate::looked::counts;
use crate::{Block, BlockId, Fate, Letters, Page, PageId, Spot, Standing};
use std::borrow::Cow;
use std::sync::Arc;

const DRAWERS: usize = 128;

/// The pages of a graph, or those a window holds. A copy shares everything with the original; a change copies the one
/// page and 1/128 of the table.
#[derive(Clone, Debug)]
pub struct Pages {
    drawers: Arc<Vec<Drawer>>,
}

/// In the order of their ids.
type Drawer = Arc<Vec<Arc<Page>>>;

/// Where a spot is now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stand {
    /// In the block with this number in the row of the page, at this byte of its text.
    At { page: PageId, position: usize, at: usize },
    /// The block never was; a letter would make it (R5).
    Never,
    /// It is on a page that is not among these.
    NotHeld(PageId),
}

impl Default for Pages {
    fn default() -> Self {
        Pages { drawers: Arc::new(vec![Arc::default(); DRAWERS]) }
    }
}

impl Pages {
    fn drawer(page: PageId) -> usize {
        page.0.count() as usize % DRAWERS
    }

    pub fn get(&self, page: PageId) -> Option<&Arc<Page>> {
        let drawer = &self.drawers[Self::drawer(page)];
        drawer.binary_search_by_key(&page, |p| p.id).ok().map(|i| &drawer[i])
    }

    pub fn put(&mut self, page: Arc<Page>) {
        let drawer = Arc::make_mut(&mut Arc::make_mut(&mut self.drawers)[Self::drawer(page.id)]);
        match drawer.binary_search_by_key(&page.id, |p| p.id) {
            Ok(i) => drawer[i] = page,
            Err(i) => drawer.insert(i, page),
        }
    }

    pub fn remove(&mut self, page: PageId) {
        Arc::make_mut(&mut Arc::make_mut(&mut self.drawers)[Self::drawer(page)]).retain(|p| p.id != page);
    }

    pub fn iter(&self) -> impl Iterator<Item = &Arc<Page>> {
        self.drawers.iter().flat_map(|d| d.iter()).inspect(|_| counts(|l| l.pages += 1))
    }

    /// The pages that are otherwise here than there, or not there at all.
    pub fn differing(&self, other: &Pages) -> Vec<PageId> {
        let drawers = self.drawers.iter().zip(other.drawers.iter()).filter(|(a, b)| !Arc::ptr_eq(a, b));
        let is_other = |page: &&Arc<Page>| other.get(page.id).is_none_or(|p| !Arc::ptr_eq(p, page));
        drawers.flat_map(|(here, _)| here.iter().filter(is_other)).map(|p| p.id).collect()
    }

    /// Those of them that say something else, or have another file or name: not only a lead more, a mark where letters have
    /// gone, a removed block that now stands on another page, or something hidden that was there.
    pub fn rewritten(&self, before: &Pages) -> Vec<PageId> {
        fn standing(page: &Page) -> impl Iterator<Item = (BlockId, u16, Cow<'_, str>)> {
            page.row().iter().filter(|b| b.stands()).map(|b| (b.id, b.depth, b.whole_text()))
        }
        let is_same = |page: &PageId| match (self.get(*page), before.get(*page)) {
            (Some(now), Some(was)) => {
                (&now.file, &now.name) == (&was.file, &was.name) && standing(now).eq(standing(was))
            }
            _ => false,
        };
        self.differing(before).into_iter().filter(|p| !is_same(p)).collect()
    }

    /// Of a page that is held in pieces, only these after a change.
    pub(crate) fn recut(&mut self, before: &Pages) {
        for page in self.differing(before) {
            let cut = self.get(page).and_then(|p| p.pieces().map(|pieces| p.cut(pieces)));
            if let (Some(cut), Some(page)) = (cut, self.change(page)) {
                *page = cut;
            }
        }
    }
    /// "Not held" may be taken for "not there" by whoever hears it, so it is noted as well.
    fn noted(&self, stand: Stand) -> Stand {
        if matches!(stand, Stand::NotHeld(page) if self.get(page).is_some()) {
            crate::beyond::misses();
        }
        stand
    }

    pub(crate) fn change(&mut self, page: PageId) -> Option<&mut Page> {
        let drawer = Arc::make_mut(&mut Arc::make_mut(&mut self.drawers)[Self::drawer(page)]);
        let i = drawer.binary_search_by_key(&page, |p| p.id).ok()?;
        Some(Arc::make_mut(&mut drawer[i]))
    }

    /// Finds a block that was seen on `page`, wherever it has gone since; also one that is only remembered. And one that was
    /// wished for there and has begun where the block beside it was by then (C4).
    pub fn find(&self, page: PageId, block: BlockId) -> Stand {
        self.noted(self.seek(page, block))
    }
    fn seek(&self, page: PageId, block: BlockId) -> Stand {
        let mut page = page;
        let mut asked = vec![];
        loop {
            let Some(p) = self.get(page) else { return Stand::NotHeld(page) };
            if asked.contains(&page) {
                return Stand::NotHeld(page); // what is held here in pieces can't say it
            }
            asked.push(page);
            let Some(position) = p.remembered_position(block) else {
                match p.began_on(block) {
                    Some(to) => page = to,
                    None if p.pieces().is_some_and(|asked| !asked.contains(&block)) => return Stand::NotHeld(page),
                    None => return Stand::Never,
                }
                continue;
            };
            match p.row()[position].standing {
                Standing::Moved(to) => page = to,
                _ => return Stand::At { page, position, at: 0 },
            }
        }
    }

    /// The same of many blocks that were seen on one page; each page is gone through once.
    pub fn find_all(&self, page: PageId, blocks: &[BlockId]) -> Vec<Stand> {
        self.find_all_by(page, blocks).0
    }

    /// With it the pages that were asked: as long as these are the same, so is the answer.
    pub fn find_all_by(&self, page: PageId, blocks: &[BlockId]) -> (Vec<Stand>, Vec<PageId>) {
        let mut found = vec![Stand::Never; blocks.len()];
        let mut asked = vec![];
        let mut open: Vec<(PageId, Vec<usize>)> = vec![(page, (0..blocks.len()).collect())];
        while let Some((page, these)) = open.pop() {
            asked.push(page);
            let is_in_a_circle = asked.iter().filter(|p| **p == page).count() > blocks.len();
            let Some(p) = self.get(page).filter(|_| !is_in_a_circle) else {
                these.into_iter().for_each(|i| found[i] = Stand::NotHeld(page));
                continue;
            };
            let ids: Vec<BlockId> = these.iter().map(|i| blocks[*i]).collect();
            for (i, position) in these.into_iter().zip(p.remembered_positions(&ids)) {
                let to = match position.map(|at| (at, p.row()[at].standing)) {
                    Some((_, Standing::Moved(to))) => to,
                    Some((position, _)) => {
                        found[i] = Stand::At { page, position, at: 0 };
                        continue;
                    }
                    None => match p.began_on(blocks[i]) {
                        Some(to) => to,
                        None if p.pieces().is_some_and(|asked| !asked.contains(&blocks[i])) => {
                            found[i] = self.noted(Stand::NotHeld(page));
                            continue;
                        }
                        None => continue,
                    },
                };
                match open.iter_mut().find(|(page, _)| *page == to) {
                    Some((_, others)) => others.push(i),
                    None => open.push((to, vec![i])),
                }
            }
        }
        (found, asked)
    }

    /// Those of the blocks, seen on one page, that stand somewhere now, and where.
    pub fn standing(&self, page: PageId, blocks: &[BlockId]) -> Vec<(BlockId, PageId)> {
        let stands = blocks.iter().zip(self.find_all(page, blocks));
        stands.filter_map(|(block, stand)| Some((*block, self.is_here(&stand)?))).collect()
    }

    /// The page of a block that is not only remembered there.
    pub fn is_here(&self, stand: &Stand) -> Option<PageId> {
        let Stand::At { page, position, .. } = stand else { return None };
        self.get(*page)?.row()[*position].is_here().then_some(*page)
    }

    /// The block that was seen on `page`, where it stands now.
    pub fn block(&self, page: PageId, block: BlockId) -> Option<(&Arc<Page>, usize)> {
        self.remembered_block(page, block).filter(|(page, position)| page.row()[*position].is_here())
    }
    /// Also one that is removed, where it stood.
    pub fn remembered_block(&self, page: PageId, block: BlockId) -> Option<(&Arc<Page>, usize)> {
        match self.find(page, block) {
            Stand::At { page, position, .. } => self.get(page).map(|p| (p, position)),
            _ => None,
        }
    }

    /// Where a spot is now (R2). Behind a letter that nobody knows any more is the end of its block.
    pub fn stand(&self, spot: Spot) -> Stand {
        self.noted(self.follow(spot))
    }
    fn follow(&self, spot: Spot) -> Stand {
        let Some(home) = self.get(spot.page) else { return Stand::NotHeld(spot.page) };
        let mut stand = self.seek(spot.page, spot.block);
        let mut lead = None;
        if stand == Stand::Never || matches!(stand, Stand::NotHeld(page) if page == home.id) {
            lead = home.lead(spot.block.0);
            let Some(to) = lead else { return stand };
            stand = self.follow(to);
        }
        let Some(letter) = spot.behind else { return stand };
        let led = stand.clone();
        while let Stand::At { page, position, .. } = stand {
            let block = &self.get(page).expect("just found").row()[position];
            match block.find(letter) {
                Some(Found::Here(at)) => return Stand::At { page, position, at },
                Some(Found::Taken(to)) => stand = self.seek(to.page, to.block),
                None if lead.is_some() => return led,
                None => match home.lead(letter) {
                    Some(to) => return self.follow(to),
                    None => return Stand::At { page, position, at: block.text().len() },
                },
            }
        }
        stand
    }

    /// Where these letters stand now, or are remembered; one entry for each block.
    pub fn letters(&self, letters: &Letters) -> Vec<Letters> {
        let mut found: Vec<Letters> = Vec::new();
        self.gather(letters, &mut found);
        found
    }

    fn gather(&self, letters: &Letters, found: &mut Vec<Letters>) {
        let Some((page, position)) = self.remembered_block(letters.page, letters.block) else { return };
        let block: &Block = &page.row()[position];
        for run in &letters.runs {
            for s in block.stretches() {
                let (from, to) = (run.first.max(s.run.first), run.first.plus(run.len).min(s.run.first.plus(s.run.len)));
                if from >= to {
                    continue;
                }
                let part = crate::Run::new(from, to.since(from));
                if let Fate::Taken(to) = s.fate {
                    self.gather(&Letters { page: to.page, block: to.block, runs: vec![part] }, found);
                } else if let Some(there) = found.iter_mut().find(|l| l.block == block.id) {
                    there.runs.push(part);
                } else {
                    found.push(Letters { page: page.id, block: block.id, runs: vec![part] });
                }
            }
        }
    }
}
