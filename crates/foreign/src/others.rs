//! What other programs did to each other's texts is never ours: whoever writes now is taken to know it (T6).
use crate::line::{Letter, Line, runs_of};
use crate::matching::common;
use crate::read::ids;
use crate::runs::RunSet;
use crate::{Seen, Version};
use rules::{Block, BlockId, Stamp};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Of each version what another program changed with it.
pub(crate) struct Steps {
    steps: Vec<Option<Step>>,
    page: Vec<Line>,
}

impl Steps {
    pub(crate) fn of(seen: &Seen) -> Self {
        let on_page = RunSet::seen_in(seen.page.row());
        let blocks: HashSet<BlockId> = ids(seen.page.row()).collect();
        let step = |pair: &[Version]| (!pair[1].ours).then(|| Step::of(pair, &on_page, &blocks));
        let steps = std::iter::once(None).chain(seen.versions.windows(2).map(step)).collect();
        Steps { steps, page: seen.page.row().iter().map(|b| Line::seen(b)).collect() }
    }

    /// The row he had read, and in it what other programs have changed since the version of this number. So what differs between
    /// it and the page is ours.
    pub(crate) fn since(&self, read: usize, mut row: Vec<Line>) -> Vec<Line> {
        let mut later = self.steps[read + 1..].iter().flatten().peekable();
        if later.peek().is_none() {
            return row;
        }
        let was = row.clone();
        let mut lacked = HashMap::new();
        later.for_each(|step| step.goes_into(&mut row, &mut lacked));
        self.put_as_on_page(&mut row, &lacked);
        self.hold_apart(&mut row, &was);
        row
    }

    /// Two words that a blank holds apart on the page stay two, though he may not know the blank; but not what he had read as one.
    /// Of several it is the last: what we have written between them stands in front of his (R2), with a blank before it.
    fn hold_apart(&self, row: &mut [Line], was: &[Line]) {
        let is_one =
            |a: Stamp, b: Stamp| was.iter().any(|l| l.letters.windows(2).any(|w| w[0].stamp == a && w[1].stamp == b));
        let page: HashMap<BlockId, &Line> = self.page.iter().map(|l| (l.id, l)).collect();
        for line in row {
            let Some(there) = page.get(&line.id).filter(|there| there.letters.len() > line.letters.len()) else {
                continue;
            };
            let place: HashMap<Stamp, usize> = there.letters.iter().enumerate().map(|(i, l)| (l.stamp, i)).collect();
            let mut letters: Vec<Letter> = Vec::new();
            for letter in line.letters.drain(..) {
                let ends = letters.last().filter(|l| !l.is_blank() && !letter.is_blank());
                let ends = ends.and_then(|l| Some((*place.get(&l.stamp)?, *place.get(&letter.stamp)?)));
                let between = ends.and_then(|(a, b)| there.letters.get(a + 1..b)?.iter().rfind(|l| l.is_blank()));
                let between = between.filter(|_| letters.last().is_some_and(|l| !is_one(l.stamp, letter.stamp)));
                letters.extend(between);
                letters.push(letter);
            }
            line.letters = letters;
        }
    }

    /// Words of ours that he had read and a later one lacked stand on the page where we have put them then.
    fn put_as_on_page(&self, row: &mut [Line], lacked: &HashMap<Stamp, Letter>) {
        let place = |row: &[Line], stamp: Stamp| {
            let at = |line: &Line| line.letters.iter().position(|l| l.stamp == stamp);
            row.iter().enumerate().find_map(|(i, line)| Some((i, at(line)?)))
        };
        let is_lacked = |l: &Letter| lacked.contains_key(&l.stamp);
        for line in self.page.iter().filter(|line| !lacked.is_empty() && line.letters.iter().any(is_lacked)) {
            for (n, letter) in line.letters.iter().enumerate().filter(|(_, l)| is_lacked(l)) {
                let (before, behind) = (&line.letters[..n], &line.letters[n + 1..]);
                let to = before.iter().rev().find_map(|l| place(row, l.stamp)).map(|(i, at)| (i, at + 1));
                let to = to.or_else(|| Some((row.iter().position(|l| l.id == line.id)?, 0)));
                let Some((i, mut at)) = to.or_else(|| behind.iter().find_map(|l| place(row, l.stamp))) else {
                    continue;
                };
                if let Some((was, from)) = place(row, letter.stamp) {
                    row[was].letters.remove(from);
                    at -= usize::from(was == i && from < at);
                }
                row[i].letters.insert(at, lacked[&letter.stamp]);
            }
        }
    }
}

/// What one version of another program has changed. What he only lacked, as he had not seen it, stands on the page still, and has
/// not gone.
struct Step {
    order: Vec<BlockId>,
    gone: HashSet<BlockId>,
    gone_letters: RunSet,
    /// Words that he lacked, and that are on the page still.
    lacked: HashSet<Stamp>,
    /// By their number in the order: blocks that are new or changed, each with its depth if that is.
    changed: HashMap<usize, (Line, bool)>,
    new: HashSet<BlockId>,
    put_elsewhere: HashSet<BlockId>,
    /// In which of the changed blocks the letters stood, and where they stand now.
    was_in: HashMap<Stamp, BlockId>,
    is_in: HashMap<Stamp, BlockId>,
}

impl Step {
    fn of(pair: &[Version], on_page: &RunSet, blocks: &HashSet<BlockId>) -> Self {
        let here = |row: &[Arc<Block>]| row.iter().filter(|b| b.is_here()).cloned().collect::<Vec<_>>();
        let [old, new] = [here(&pair[0].row), here(&pair[1].row)];
        let [old_ids, order]: [Vec<BlockId>; 2] = [&old, &new].map(|row| ids(row).collect());
        let was: HashMap<BlockId, &Arc<Block>> = old.iter().map(|b| (b.id, b)).collect();
        let is: HashSet<BlockId> = order.iter().copied().collect();
        let letters = |b: &Block| b.letters(0..b.text().len());
        let is_same = |a: &Arc<Block>, b: &Arc<Block>| {
            Arc::ptr_eq(a, b) || a.depth == b.depth && a.text() == b.text() && letters(a) == letters(b)
        };
        let is_left = |b: &Arc<Block>| was.get(&b.id).is_some_and(|old| is_same(old, b));
        let changed = new.iter().enumerate().filter(|(_, b)| !is_left(b));
        let is_deeper = |b: &Arc<Block>| was.get(&b.id).is_none_or(|old| old.depth != b.depth);
        let changed: HashMap<usize, _> = changed.map(|(i, b)| (i, (Line::seen(b), is_deeper(b)))).collect();
        let home = |lines: &mut dyn Iterator<Item = &Line>| -> HashMap<Stamp, BlockId> {
            lines.flat_map(|line| line.letters.iter().map(|l| (l.stamp, line.id))).collect()
        };
        let is_in = home(&mut changed.values().map(|c| &c.0));
        let touched: HashSet<BlockId> = changed.values().map(|c| c.0.id).collect();
        let left = old.iter().filter(|b| touched.contains(&b.id) || !is.contains(&b.id));
        let was_in = home(&mut left.map(|b| Line::seen(b)).collect::<Vec<_>>().iter());
        let gone = was_in.keys().filter(|l| !is_in.contains_key(l) && !on_page.holds(**l)).copied();
        let lacked = was_in.keys().filter(|l| !is_in.contains_key(l) && on_page.holds(**l)).copied();
        Step {
            lacked: lacked.collect(),
            gone_letters: RunSet::of(runs_of(gone)),
            gone: was.keys().filter(|id| !is.contains(id) && !blocks.contains(id)).copied().collect(),
            new: is.iter().filter(|id| !was.contains_key(id)).copied().collect(),
            put_elsewhere: put_elsewhere(&old_ids, &order),
            order,
            changed,
            was_in,
            is_in,
        }
    }

    /// He has put it into another block.
    fn has_moved(&self, letter: Stamp) -> bool {
        let is = self.is_in.get(&letter);
        is.is_some() && self.was_in.get(&letter).is_some_and(|was| Some(was) != is)
    }

    fn goes_into(&self, row: &mut Vec<Line>, lacked: &mut HashMap<Stamp, Letter>) {
        let moved: HashSet<Stamp> = self.is_in.keys().filter(|l| self.has_moved(**l)).copied().collect();
        // of these he takes along what is here
        let letters = |row: &[Line]| row.iter().flat_map(|l| &l.letters).map(|l| l.stamp).collect::<Vec<_>>();
        let here: HashSet<Stamp> = match moved.is_empty() {
            true => HashSet::new(),
            false => letters(row).into_iter().filter(|l| moved.contains(l)).collect(),
        };
        if !self.lacked.is_empty() {
            let these = row.iter().flat_map(|l| &l.letters).filter(|l| self.lacked.contains(&l.stamp));
            lacked.extend(these.map(|l| (l.stamp, *l)));
        }
        row.retain(|line| !self.gone.contains(&line.id));
        if !moved.is_empty() || !self.gone_letters.is_empty() {
            for line in row.iter_mut() {
                line.letters.retain(|l| !moved.contains(&l.stamp) && !self.gone_letters.holds(l.stamp));
            }
        }
        let comes_along = |l: &Letter| !l.is_blank() && here.contains(&l.stamp);
        for (i, id) in self.order.iter().enumerate() {
            let (changed, is_elsewhere) = (self.changed.get(&i), self.put_elsewhere.contains(id));
            if changed.is_none() && !is_elsewhere {
                continue;
            }
            let place = |row: &[Line], id: &BlockId| row.iter().position(|l| l.id == *id);
            let behind = |row: &[Line]| self.order[..i].iter().rev().find_map(|id| place(row, id)).map_or(0, |i| i + 1);
            let at = match (place(row, id), changed) {
                (Some(at), _) if is_elsewhere => {
                    let line = row.remove(at);
                    let at = behind(row);
                    row.insert(at, line);
                    at
                }
                (Some(at), _) => at,
                (None, Some((line, _))) if self.new.contains(id) || line.letters.iter().any(comes_along) => {
                    let at = behind(row);
                    row.insert(at, Line { letters: vec![], ..line.clone() });
                    at
                }
                _ => continue, // one that he had not read
            };
            let Some((new, is_deeper)) = changed else { continue };
            let line = &mut row[at];
            if *is_deeper {
                line.depth = new.depth;
            }
            let there: HashSet<Stamp> = line.letters.iter().map(|l| l.stamp).collect();
            let is_known = |l: &&Letter| {
                there.contains(&l.stamp) || here.contains(&l.stamp) || !self.was_in.contains_key(&l.stamp)
            };
            let mut letters: Vec<Letter> = new.letters.iter().filter(is_known).copied().collect();
            // what is ours stays behind the letter it stands behind
            let mut at = 0;
            for letter in &line.letters {
                if let Some(i) = letters.iter().position(|l| l.stamp == letter.stamp) {
                    at = i + 1;
                } else {
                    letters.insert(at, *letter);
                    at += 1;
                }
            }
            line.letters = letters;
        }
    }
}

fn put_elsewhere(old: &[BlockId], new: &[BlockId]) -> HashSet<BlockId> {
    let number: HashMap<BlockId, u32> = old.iter().zip(0..).map(|(id, n)| (*id, n)).collect();
    let new: Vec<u32> = new.iter().filter_map(|id| number.get(id)).copied().collect();
    if new.is_sorted() {
        return HashSet::new();
    }
    let here: HashSet<u32> = new.iter().copied().collect();
    let was: Vec<u32> = (0..old.len() as u32).filter(|n| here.contains(n)).collect();
    let fixed: HashSet<u32> = common(&was, &new).into_iter().flat_map(|c| was[c.old..c.old + c.len].to_vec()).collect();
    here.into_iter().filter(|n| !fixed.contains(n)).map(|n| old[n as usize]).collect()
}
