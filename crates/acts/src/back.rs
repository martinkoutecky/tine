//! What an edit did, and its reverse on the text as it is by then (T8). Done to the reverse itself, it is Redo.
use crate::Seen;
use crate::away::{Away, away, found_on, roots_of};
use crate::found::Found;
use page::print_of;
use rules::{
    Block, BlockId, Change, Edit, Fate, Letters, Page, PageId, Pages, Place, Run, Seat, Spot, Stamp, Stand, apply,
};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Default)]
pub struct Back {
    /// In the order in which it is done.
    by_change: Vec<Reverse>,
    /// Letters that must stand as the edit has put them, each run whole.
    put: Vec<Letters>,
    /// Blocks and what they were moved under.
    moved: Vec<(Seat, PageId, Option<BlockId>)>,
}

/// The reverse of one change.
#[derive(Clone, Debug)]
enum Reverse {
    Do(Change),
    /// Letters go back to where they were, with all that was written among them and behind them since: from `first` on
    /// up to the letter before `next`.
    Take {
        from: Seat,
        first: Stamp,
        next: Option<Stamp>,
        to: Spot,
    },
    /// A block goes back to where it stood.
    Move {
        block: Seat,
        to: Stood,
    },
    /// A block that stands elsewhere only because what it stood under was taken away goes under it again, unless somebody
    /// has moved it since.
    Lower {
        block: Seat,
        stood: (PageId, Option<BlockId>),
        to: Stood,
    },
    /// The page has its file and its name again, unless it has got others since.
    File {
        page: PageId,
        name: String,
        file: Option<String>,
        now: Option<String>,
    },
    Name {
        page: PageId,
        name: String,
        now: String,
    },
    /// Blocks that have come back go again, if each says what it said when it was away.
    Remove {
        page: PageId,
        blocks: Vec<Seen>,
    },
    /// Blocks that were made go, but for what others have written there (C6).
    Unmake {
        page: PageId,
        blocks: Vec<(BlockId, Run)>,
    },
}

/// Where a block stood in the row, also among what was deleted there: that may come back (T8).
#[derive(Clone, Copy, Debug)]
struct Stood {
    place: Place,
    /// The nearest one that was away between the place and the block.
    behind: Option<BlockId>,
}

impl Stood {
    fn of(page: &Page, position: usize) -> Self {
        let (row, depth) = (page.row(), page.row()[position].depth);
        let is_sister_or_parent = |i: &usize| row[*i].is_here() && row[*i].depth <= depth;
        let mut between = (1..position).rev().take_while(|i| !is_sister_or_parent(i));
        let behind = between.find(|i| !row[*i].is_here() && row[*i].depth == depth).map(|i| row[i].id);
        Stood { place: page.place_of(position), behind }
    }

    /// The place on the pages as they are now.
    fn now(&self, pages: &Pages) -> Place {
        let Place { page, after, .. } = self.place;
        let is_still_there = |block: &BlockId| {
            let Some(page) = pages.get(page) else { return false };
            let Some(position) = page.remembered_position(*block) else { return false };
            let above = after.map_or(Some(0), |after| page.remembered_position(after));
            if page.row()[position].is_here() {
                page.place_of(position) == self.place
            } else {
                above.is_some_and(|above| above < position)
            }
        };
        Place { after: self.behind.filter(is_still_there).or(after), ..self.place }
    }
}

impl Back {
    /// `before`: the pages on which the edit was made.
    pub fn of(before: &Pages, edit: &Edit) -> Self {
        let mut back = Back::default();
        let mut now = before.clone();
        let mut left = &edit.0[..];
        while !left.is_empty() {
            let (these, behind) = left.split_at(typed_together(left, &now));
            let after = apply(&now, &Edit(these.to_vec()));
            let reverse = match these {
                [change] => back.reverse_of(change, &now, &after),
                many => back.reverse_of_typed(many, &after),
            };
            back.by_change.splice(0..0, reverse);
            (now, left) = (after, behind);
        }
        back.settle(&now);
        back
    }

    /// The blocks that came by the edit, and go with it.
    pub fn made(&self) -> impl Iterator<Item = BlockId> {
        self.by_change.iter().flat_map(|reverse| match reverse {
            Reverse::Unmake { blocks, .. } => blocks.iter().map(|(id, _)| *id).collect(),
            Reverse::Remove { blocks, .. } => blocks.iter().map(|seen| seen.block).collect(),
            _ => vec![],
        })
    }

    /// One more edit, made after this one, goes back together with it; `after`: the pages as both have left them.
    pub fn join(&mut self, next: Back, after: &Pages) {
        self.by_change.splice(0..0, next.by_change);
        self.put.extend(next.put);
        self.moved.extend(next.moved);
        self.settle(after);
    }

    /// The same of one that was made later, on the pages `before`. What others have changed between the two is not taken for
    /// what this has left: it is in the way still.
    pub fn join_later(&mut self, next: Back, before: &Pages, after: &Pages) {
        let is_as_put = |put: &Letters| Back { put: vec![put.clone()], ..Back::default() }.is_as_put(before);
        let (stood, was_changed) = std::mem::take(&mut self.put).into_iter().partition(is_as_put);
        let is_there = |(seat, page, under): &(Seat, PageId, _)| stands_under(before, *seat) == Some((*page, *under));
        let (stands, was_moved): (Vec<_>, Vec<_>) = std::mem::take(&mut self.moved).into_iter().partition(is_there);
        (self.put, self.moved) = (stood, stands);
        self.join(next, after);
        self.put.extend::<Vec<Letters>>(was_changed);
        self.moved.extend(was_moved);
    }

    /// Does everything stand as the edit has left it, and is what it took away still away?
    pub fn stands(&self, pages: &Pages) -> bool {
        if !self.is_as_put(pages) {
            return false;
        }
        let is_quiet = |r: &Reverse| !matches!(r, Reverse::Do(Change::Wake { .. })) && !r.takes_away();
        self.by_change.iter().all(is_quiet) || {
            let went = self.goes_back(pages);
            went.is_all && went.was_away
        }
    }

    /// Goes back, if what the edit has put there stands so. Of what it took away others may have brought back some.
    pub fn if_stands(&self, pages: &Pages) -> Option<Edit> {
        let went = self.is_as_put(pages).then(|| self.goes_back(pages))?;
        went.is_all.then_some(went.edit)
    }

    fn is_as_put(&self, pages: &Pages) -> bool {
        self.put.iter().all(|l| is_whole(pages, l))
            && self.moved.iter().all(|(seat, page, under)| stands_under(pages, *seat) == Some((*page, *under)))
    }

    /// Goes back, as far as others have not written there since.
    pub fn reverse(&self, pages: &Pages) -> Edit {
        self.goes_back(pages).edit
    }

    /// A page on which others have written keeps its file.
    fn goes_back(&self, pages: &Pages) -> Went {
        let mut now = pages.clone();
        let mut edit = Edit::default();
        let (mut is_all, mut was_away) = (true, true);
        for reverse in &self.by_change {
            was_away &= reverse.is_still_away(&now);
            let (changes, is_whole) = reverse.changes(&now);
            is_all &= is_whole;
            let changes = Edit(changes);
            now = apply(&now, &changes);
            edit.0.extend(changes.0);
        }
        // what was moved to a page that had no file goes back all the same: the file is theirs then
        let goes_back: Vec<PageId> =
            edit.0.iter().filter_map(|c| if let Change::Move { page, .. } = c { Some(*page) } else { None }).collect();
        // one that has its file again at the end was only emptied on the way
        let says_something = |page: PageId| now.get(page).is_some_and(|p| p.file.is_none() && !p.says_nothing());
        edit.0.retain(|c| match c {
            Change::File { page, file: None } if says_something(*page) => {
                is_all &= goes_back.contains(page);
                false
            }
            _ => true,
        });
        Went { edit, is_all, was_away }
    }

    /// As `reverse`, but a block in which somebody has changed since what the edit put there is left as it is.
    pub fn reverse_where_it_stands(&self, pages: &Pages) -> Edit {
        let changed: Vec<BlockId> = self.put.iter().filter(|l| !is_whole(pages, l)).map(|l| l.block).collect();
        let is_there = |r: &&Reverse| match r {
            Reverse::Do(Change::Erase { letters }) => !changed.contains(&letters.block),
            Reverse::Do(Change::Wake { letters, .. }) => letters.iter().all(|l| !changed.contains(&l.block)),
            _ => true,
        };
        let by_change = self.by_change.iter().filter(is_there).cloned().collect();
        Back { by_change, ..Back::default() }.reverse(pages)
    }

    /// The page had a file before the edit, and has none by it.
    pub fn is_deletion_of(&self, page: PageId) -> bool {
        let mut files = self.by_change.iter().filter_map(|r| match r {
            Reverse::File { page: p, file, now, .. } if *p == page => Some((file, now)),
            _ => None,
        });
        let Some((before, left)) = files.next() else { return false };
        left.is_none() && files.next_back().map_or(before, |(first, _)| first).is_some()
    }

    /// The pages are called as the edit has left them.
    pub fn names_stand(&self, pages: &Pages) -> bool {
        self.by_change.iter().all(|r| match r {
            Reverse::Name { page, now, .. } => pages.get(*page).is_some_and(|p| p.name == *now),
            _ => true,
        })
    }

    /// The name that the edit gave this page.
    pub fn name_given(&self, page: PageId) -> Option<&str> {
        self.by_change.iter().find_map(|r| match r {
            Reverse::Name { page: p, now, .. } if *p == page => Some(now.as_str()),
            _ => None,
        })
    }

    pub fn has_put(&self, letter: Stamp) -> bool {
        self.put.iter().flat_map(|l| &l.runs).any(|r| r.holds(letter))
    }
    pub fn has_put_anything(&self) -> bool {
        !self.put.is_empty()
    }
    /// The letters that went.
    pub fn erased(&self) -> impl Iterator<Item = &Run> {
        let woken = self.by_change.iter().filter_map(|r| match r {
            Reverse::Do(Change::Wake { letters, .. }) => Some(letters),
            _ => None,
        });
        woken.flatten().flat_map(|l| &l.runs)
    }

    fn reverse_of(&mut self, change: &Change, before: &Pages, after: &Pages) -> Vec<Reverse> {
        match change {
            Change::Type { spot, first, text } if !text.is_empty() => {
                let run = Run::new(*first, text.len() as u32);
                let Stand::At { page, position, .. } = after.stand(Spot { behind: Some(run.last()), ..*spot }) else {
                    return vec![];
                };
                let Some(block) = after.get(page).map(|p| p.row()[position].id) else { return vec![] };
                let letters = Letters { page, block, runs: vec![run] };
                let mut back = vec![Reverse::Do(Change::Erase { letters: letters.clone() })];
                if before.stand(*spot) == Stand::Never {
                    back.push(Reverse::Unmake { page, blocks: vec![(block, Run::new(*first, 0))] });
                } else if !is_here(before, page, block) {
                    back.push(gone_again(before, page, &[block]));
                }
                self.put.push(letters);
                back
            }
            Change::Erase { letters } => {
                let stood: Vec<Letters> = before.letters(letters).into_iter().map(|l| standing(before, l)).collect();
                vec![Reverse::Do(Change::Wake { page: letters.page, blocks: vec![], letters: stood })]
            }
            Change::Hide { letters } => {
                let stood = before.letters(letters).into_iter().map(|l| those(before, l, |f| *f == Fate::Stands));
                stood.map(|letters| Reverse::Do(Change::Show { letters })).collect()
            }
            Change::Show { letters } => {
                let hidden = before.letters(letters).into_iter().map(|l| those(before, l, is_hidden));
                hidden.map(|letters| Reverse::Do(Change::Hide { letters })).collect()
            }
            Change::Take { letters, to } => {
                let there = before.letters(letters);
                there
                    .iter()
                    .flat_map(|l| l.runs.iter().filter_map(|run| back_to(before, after, l, *run, *to)))
                    .collect()
            }
            Change::Put { place, blocks } => {
                let run = |b: &rules::Fresh| Run::new(b.first, b.text.len() as u32);
                let ids: Vec<BlockId> = blocks.iter().map(|b| b.id).collect();
                let is_made = after.find_all(place.page, &ids).into_iter().map(|s| matches!(s, Stand::At { .. }));
                let blocks = blocks.iter().zip(is_made).filter(|(_, is_made)| *is_made).map(|(b, _)| (b.id, run(b)));
                let blocks: Vec<_> = blocks.collect();
                vec![Reverse::Unmake { page: place.page, blocks }]
            }
            Change::Move { page, roots, .. } => {
                let stood = roots.iter().filter_map(|root| {
                    let (from, position) = before.remembered_block(*page, *root)?;
                    let (to, now) = after.remembered_block(*page, *root)?;
                    self.moved.push((
                        Seat { page: *page, block: *root },
                        to.id,
                        to.parent(now).map(|i| to.row()[i].id),
                    ));
                    Some(Reverse::Move { block: Seat { page: to.id, block: *root }, to: Stood::of(from, position) })
                });
                stood.collect()
            }
            Change::Remove { page, blocks } => {
                let stood = before.find_all(*page, blocks).into_iter().map(|stand| stands_here(before, stand));
                let blocks: Vec<BlockId> =
                    blocks.iter().zip(stood).filter(|(_, stood)| *stood).map(|(b, _)| *b).collect();
                let lifted = lifted(before, after, *page);
                std::iter::once(Reverse::Do(Change::Wake { page: *page, blocks, letters: vec![] }))
                    .chain(lifted)
                    .collect()
            }
            Change::Wake { page, blocks, letters } => {
                let stood = before.find_all(*page, blocks).into_iter().map(|stand| stands_here(before, stand));
                let blocks: Vec<BlockId> =
                    blocks.iter().zip(stood).filter(|(_, stood)| !*stood).map(|(b, _)| *b).collect();
                self.put.extend(letters.iter().flat_map(|l| after.letters(l)));
                let erase = letters.iter().map(|l| Reverse::Do(Change::Erase { letters: l.clone() }));
                erase.chain([gone_again(before, *page, &blocks)]).collect()
            }
            Change::File { page, .. } => {
                let file = |pages: &Pages| pages.get(*page).and_then(|p| p.file.clone());
                let name = before.get(*page).map(|p| p.name.clone());
                let back = |name| Reverse::File { page: *page, name, file: file(before), now: file(after) };
                name.map(back).into_iter().collect()
            }
            Change::Name { page, name: now } => {
                let name = before.get(*page).map(|p| p.name.clone());
                name.map(|name| Reverse::Name { page: *page, name, now: now.clone() }).into_iter().collect()
            }
            Change::Type { .. } | Change::Lead { .. } => vec![],
        }
    }

    /// Of `typed_together`: they go together, too.
    fn reverse_of_typed(&mut self, changes: &[Change], after: &Pages) -> Vec<Reverse> {
        let typed = changes.iter().filter_map(|change| match change {
            Change::Type { spot, first, text } => Some((spot, Run::new(*first, text.len() as u32))),
            _ => None,
        });
        let (spots, runs): (Vec<&Spot>, Vec<Run>) = typed.unzip();
        let Some((page, position)) = spots.first().and_then(|s| after.block(s.page, s.block)) else { return vec![] };
        let letters = Letters { page: page.id, block: page.row()[position].id, runs };
        self.put.push(letters.clone());
        vec![Reverse::Do(Change::Erase { letters })]
    }

    /// Of what was put in, only what is left standing.
    fn settle(&mut self, after: &Pages) {
        let put = std::mem::take(&mut self.put);
        let stands = put.iter().flat_map(|l| after.letters(l)).map(|l| standing(after, l));
        self.put = stands.filter(|l| !l.runs.is_empty() && is_here(after, l.page, l.block)).collect();
        self.moved.retain(|(seat, page, under)| stands_under(after, *seat) == Some((*page, *under)));
        // one is remembered for every word that was typed
        self.by_change.shrink_to_fit();
        self.put.shrink_to_fit();
        self.moved.shrink_to_fit();
    }
}

/// How many changes from the first on can be seen as one: texts typed into one block that stands, behind letters that are in it.
fn typed_together(changes: &[Change], pages: &Pages) -> usize {
    let typed = |change: &Change| match change {
        Change::Type { spot, text, .. } if !text.is_empty() => Some(*spot),
        _ => None,
    };
    let Some(seat) = changes.first().and_then(typed) else { return 1 };
    let spots: Vec<Spot> =
        changes.iter().map_while(typed).take_while(|s| (s.page, s.block) == (seat.page, seat.block)).collect();
    let Some((page, position)) = pages.block(seat.page, seat.block).filter(|_| spots.len() > 1) else { return 1 };
    let behind: Vec<Run> = spots.iter().filter_map(|s| Some(Run::new(s.behind?, 1))).collect();
    let stand: HashSet<Stamp> = page.row()[position]
        .those(&behind, |fate| *fate == Fate::Stands)
        .into_iter()
        .map(|(_, run)| run.first)
        .collect();
    spots.iter().take_while(|s| s.behind.is_none_or(|letter| stand.contains(&letter))).count().max(1)
}

/// What has gone back, on trial.
struct Went {
    edit: Edit,
    /// All goes that is to go.
    is_all: bool,
    /// All that comes back was away.
    was_away: bool,
}

impl Reverse {
    /// Blocks that had come back, or a page's file: others may have written there what goes along.
    fn takes_away(&self) -> bool {
        matches!(self, Reverse::Remove { .. } | Reverse::File { file: None, .. })
    }

    /// Nobody has brought back what this would.
    fn is_still_away(&self, pages: &Pages) -> bool {
        let Reverse::Do(Change::Wake { page, blocks, letters }) = self else { return true };
        let is_erased = |l: &Letters| standing(pages, l.clone()).runs.is_empty();
        !pages.find_all(*page, blocks).into_iter().any(|stand| stands_here(pages, stand))
            && letters.iter().flat_map(|l| pages.letters(l)).all(|l| is_erased(&l))
    }

    /// And whether they do all of it.
    fn changes(&self, pages: &Pages) -> (Vec<Change>, bool) {
        let changes = match self {
            Reverse::Do(Change::Erase { letters }) => erases(pages, letters.clone()),
            Reverse::Do(change) => vec![change.clone()],
            Reverse::Take { from, first, next, to } => {
                let Some((page, position)) = pages.remembered_block(from.page, from.block) else {
                    return (vec![], true);
                };
                let block = &page.row()[position];
                let mut runs = block.all_behind(before_letter(block, *first));
                if let Some(next) = next {
                    let end = runs.iter().position(|r| r.holds(*next)).unwrap_or(runs.len());
                    let cut = runs.get(end).map(|r| Run::new(r.first, next.since(r.first)));
                    runs.truncate(end);
                    runs.extend(cut.filter(|r| r.len > 0));
                }
                vec![Change::Take { letters: Letters { page: page.id, block: block.id, runs }, to: *to }]
            }
            Reverse::Move { block, to } => {
                vec![Change::Move { page: block.page, roots: vec![block.block], place: to.now(pages) }]
            }
            Reverse::Lower { block, stood, to } => {
                let is_there = stands_under(pages, *block) == Some(*stood);
                let back = Change::Move { page: block.page, roots: vec![block.block], place: to.now(pages) };
                is_there.then_some(back).into_iter().collect()
            }
            Reverse::File { page, name, file, now } => {
                let is_it = pages.get(*page).is_some_and(|p| p.file == *now && p.name == *name);
                is_it.then(|| Change::File { page: *page, file: file.clone() }).into_iter().collect()
            }
            Reverse::Name { page, name, now } => {
                let is_it = pages.get(*page).is_some_and(|p| p.name == *now);
                is_it.then(|| Change::Name { page: *page, name: name.clone() }).into_iter().collect()
            }
            Reverse::Remove { page, blocks } => {
                let seen: HashMap<BlockId, page::Print> = blocks.iter().map(|s| (s.block, s.print)).collect();
                let is_as_seen =
                    |root: &Found, block: &Block| Some(*seen.get(&block.id)? == print_of(block, root.kind()));
                let away = away_on(pages, *page, blocks.iter().map(|s| s.block), is_as_seen);
                let is_all = away.stays.is_empty();
                return (away.changes().collect(), is_all);
            }
            Reverse::Unmake { page, blocks } => {
                let made: HashMap<BlockId, Run> = blocks.iter().copied().collect();
                let is_mine = |_: &Found, block: &Block| {
                    let own = made.get(&block.id)?;
                    Some(block.whole_letters().iter().all(|r| own.len > 0 && own.holds(r.first) && own.holds(r.last())))
                };
                let away = away_on(pages, *page, blocks.iter().map(|b| b.0), is_mine);
                let own = away.stays.iter().map(|block| (*block, made[block])).filter(|(_, own)| own.len > 0);
                let erase = own.flat_map(|(block, own)| erases(pages, Letters { page: *page, block, runs: vec![own] }));
                let erase: Vec<Change> = erase.collect();
                erase.into_iter().chain(away.changes()).collect()
            }
        };
        (changes, true)
    }
}

fn away_on(
    pages: &Pages,
    page: PageId,
    blocks: impl Iterator<Item = BlockId>,
    seen: impl Fn(&Found, &Block) -> Option<bool>,
) -> Away {
    away(&roots_of(found_on(pages, page, &blocks.collect::<Vec<_>>())), seen)
}

/// The blocks were away on these pages, and are to be so again.
fn gone_again(before: &Pages, page: PageId, blocks: &[BlockId]) -> Reverse {
    let said = |(stand, block): (Stand, &BlockId)| {
        let Stand::At { page, position, .. } = stand else { return None };
        let page = before.get(page)?;
        Some(Seen { block: *block, print: print_of(&page.row()[position], page.kind()) })
    };
    Reverse::Remove { page, blocks: before.find_all(page, blocks).into_iter().zip(blocks).filter_map(said).collect() }
}

fn is_here(pages: &Pages, page: PageId, block: BlockId) -> bool {
    stands_here(pages, pages.find(page, block))
}

fn stands_here(pages: &Pages, stand: Stand) -> bool {
    pages.is_here(&stand).is_some()
}

/// The blocks that stand under another one since the change, as theirs was taken away.
fn lifted(before: &Pages, after: &Pages, page: PageId) -> Vec<Reverse> {
    let (Some(old), Some(new)) = (before.get(page), after.get(page)) else { return vec![] };
    let was: HashMap<BlockId, Option<BlockId>> = with_parents(old).collect();
    let is_moved = |(block, under): &(BlockId, _)| was.get(block).is_some_and(|u| u != under);
    let moved: Vec<_> = with_parents(new).filter(is_moved).collect();
    if moved.is_empty() {
        return vec![];
    }
    let stood = old.positions(&moved.iter().map(|(block, _)| *block).collect::<Vec<_>>());
    let back = moved.into_iter().zip(stood).filter_map(|((block, under), position)| {
        let to = Stood::of(old, position?);
        Some(Reverse::Lower { block: Seat { page, block }, stood: (page, under), to })
    });
    back.collect()
}

/// Each block that stands on the page, and what it stands under.
fn with_parents(page: &Page) -> impl Iterator<Item = (BlockId, Option<BlockId>)> {
    let mut above: Vec<BlockId> = Vec::new();
    page.blocks().map(move |block| {
        above.truncate(block.depth.into());
        let under = above.last().copied();
        above.push(block.id);
        (block.id, under)
    })
}

/// Where a block stands: its page, and the block above it.
fn stands_under(pages: &Pages, seat: Seat) -> Option<(PageId, Option<BlockId>)> {
    let (page, position) = pages.remembered_block(seat.page, seat.block)?;
    page.row()[position].is_here().then(|| (page.id, page.parent(position).map(|i| page.row()[i].id)))
}

/// Letters that were typed go, also those that are hidden since.
fn erases(pages: &Pages, letters: Letters) -> Vec<Change> {
    let hidden = pages.letters(&letters).into_iter().map(|l| those(pages, l, is_hidden));
    let show = hidden.filter(|l| !l.runs.is_empty()).map(|letters| Change::Show { letters });
    show.chain([Change::Erase { letters }]).collect()
}

fn is_hidden(fate: &Fate) -> bool {
    matches!(fate, Fate::Hidden(_))
}

/// Those of the letters that are not erased.
fn standing(pages: &Pages, letters: Letters) -> Letters {
    those(pages, letters, Fate::is_here)
}

/// Those of the letters of one block that are in this state.
fn those(pages: &Pages, letters: Letters, are: impl Fn(&Fate) -> bool) -> Letters {
    let Some((page, position)) = pages.remembered_block(letters.page, letters.block) else {
        return Letters { runs: vec![], ..letters };
    };
    let runs = page.row()[position].those(&letters.runs, are).into_iter().map(|(_, run)| run).collect();
    Letters { runs, ..letters }
}

/// The letters are on the page, each run in one piece with nothing between.
fn is_whole(pages: &Pages, letters: &Letters) -> bool {
    let found = pages.letters(letters);
    let mut left: Vec<Run> = Vec::new();
    for there in &found {
        let Some((page, position)) = pages.remembered_block(there.page, there.block) else {
            return false;
        };
        let block = &page.row()[position];
        if !block.is_here() {
            return false;
        }
        let mut here: Vec<Run> = Vec::new(); // of this block alone: an Enter in the middle does part them
        let there = block.stretches().iter().filter(|s| s.fate.is_here());
        for run in there.map(|s| s.run) {
            // what was written between two letters and is erased again parts them no more
            match here.last_mut().filter(|l| l.last().plus(1) == run.first) {
                Some(last) => last.len += run.len,
                None => here.push(run),
            }
        }
        left.extend(here);
    }
    left.sort_unstable_by_key(|l| l.first);
    letters.runs.iter().all(|run| {
        let at = left.partition_point(|l| l.first <= run.first);
        at > 0 && left[at - 1].holds(run.first) && left[at - 1].holds(run.last())
    })
}

/// The letter that stood before this one in the block, also if it was erased.
fn before_letter(block: &Block, letter: Stamp) -> Option<Stamp> {
    let mut last = None;
    for stretch in block.stretches() {
        if stretch.run.holds(letter) {
            let nth = letter.since(stretch.run.first);
            return if nth == 0 { last } else { Some(stretch.run.first.plus(nth - 1)) };
        }
        if !matches!(stretch.fate, Fate::Taken(_)) {
            last = Some(stretch.run.last());
        }
    }
    last
}

fn back_to(before: &Pages, after: &Pages, there: &Letters, run: Run, to: Spot) -> Option<Reverse> {
    let (page, position) = before.remembered_block(there.page, there.block)?;
    let to_letter = before_letter(&page.row()[position], run.first);
    let Stand::At { page, position, .. } = after.stand(Spot { behind: None, ..to }) else {
        return None;
    };
    let block = &after.get(page)?.row()[position];
    let is_last = block.stretches().iter().position(|s| s.run.holds(run.last()))?;
    let next = if block.stretches()[is_last].run.last() == run.last() {
        let is_there = |s: &&rules::Stretch| matches!(s.fate, Fate::Stands | Fate::Erased(_));
        block.stretches()[is_last + 1..].iter().find(is_there).map(|s| s.run.first)
    } else {
        Some(run.last().plus(1))
    };
    let from = Seat { page, block: block.id };
    Some(Reverse::Take {
        from,
        first: run.first,
        next,
        to: Spot { page: there.page, block: there.block, behind: to_letter },
    })
}
