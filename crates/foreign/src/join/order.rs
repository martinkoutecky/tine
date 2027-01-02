//! Where each block stands, and whether it is here.
use super::{Goal, Joining};
use crate::line::{Letter, Line};
use crate::matching::common;
use rules::{BlockId, Stamp};
use std::collections::{BTreeSet, HashMap, HashSet};

impl Joining {
    /// The blocks in the file's order; what the file lacks, and what was moved here, behind the block it stands behind.
    pub(super) fn in_order(
        &self,
        his: &[Line],
        mut texts: HashMap<BlockId, Vec<Letter>>,
        stayed: &BTreeSet<BlockId>,
    ) -> Vec<Goal> {
        let moved = self.moved_here();
        let known: HashSet<Stamp> = self.now.iter().flat_map(|b| &b.line.letters).map(|l| l.stamp).collect();
        let is_new = |letters: &[Letter]| {
            letters.iter().any(|l| l.stands && !known.contains(&l.stamp) && !self.read.holds(l.stamp))
        };
        let mut goals: Vec<Goal> = Vec::with_capacity(self.now.len() + his.len());
        for line in his.iter().filter(|l| !moved.contains(&l.id)) {
            let letters = texts.remove(&line.id).expect("each line has its text");
            goals.push(self.line_of_his(line, letters, is_new));
        }
        self.wake_above(&mut goals);
        self.put_what_he_lacks(his, &mut goals, texts, stayed, is_new);
        self.leave_one_empty(his, &mut goals);
        let mut deepest = 0;
        for goal in goals[1..].iter_mut().filter(|g| g.is_here) {
            goal.line.depth = goal.line.depth.min(deepest);
            deepest = goal.line.depth + 1;
        }
        goals
    }

    fn line_of_his(&self, line: &Line, letters: Vec<Letter>, is_new: impl Fn(&[Letter]) -> bool) -> Goal {
        let read = self.blocks_read.get(&line.id);
        let depth = match (self.block(line.id), read) {
            (Some(now), Some(read)) if now.is_here && line.depth == read.depth => now.line.depth,
            _ => line.depth,
        };
        let has_words = letters.iter().any(|l| l.stands);
        // we have removed it, but he has changed it
        let is_changed = read.is_some_and(|b| b.text() != line.text()) && has_words || is_new(&letters);
        // a line of which we have taken all words away, and that is no block here, is none now
        let is_nothing = self.block(line.id).is_none()
            && !line.text().trim().is_empty()
            && !letters.iter().any(|l| l.stands && !l.is_blank());
        let is_here = (!self.is_gone_by_us_whole(line.id) || is_changed) && !is_nothing;
        Goal { line: Line { id: line.id, depth, letters }, is_here }
    }

    /// The blocks of the page that his text doesn't have, each behind the one it stands behind.
    fn put_what_he_lacks(
        &self,
        his: &[Line],
        goals: &mut Vec<Goal>,
        mut texts: HashMap<BlockId, Vec<Letter>>,
        stayed: &BTreeSet<BlockId>,
        is_new: impl Fn(&[Letter]) -> bool,
    ) {
        let there: HashSet<BlockId> = his.iter().map(|l| l.id).collect();
        let in_file: HashSet<Stamp> = his.iter().flat_map(|l| &l.letters).map(|l| l.stamp).collect();
        let is_shown = |l: &Letter| l.stands && !l.is_blank() && in_file.contains(&l.stamp);
        let mut placed: HashSet<BlockId> = goals.iter().map(|g| g.line.id).collect();
        let homes = goals.iter().flat_map(|g| g.line.letters.iter().map(|l| (l.stamp, g.line.id)));
        let home: HashMap<Stamp, BlockId> = homes.collect();
        // the block before it, and the one before it that is here
        let (mut last, mut last_here): (Option<BlockId>, Option<BlockId>) = (None, None);
        for block in &self.now {
            let id = block.line.id;
            if placed.contains(&id) {
                last = Some(id);
                last_here = last.filter(|_| block.is_here).or(last_here);
                continue;
            }
            let letters = texts.remove(&id).expect("each block has its text");
            // he has joined it to another
            let joined_to = block.line.letters.iter().find_map(|l| home.get(&l.stamp));
            if let (Some(to), true, false) = (joined_to, letters.is_empty(), stayed.contains(&id)) {
                last = Some(*to);
                continue;
            }
            let is_removed = self.blocks_read.contains_key(&id)
                && !there.contains(&id)
                && !stayed.contains(&id)
                && !letters.iter().any(is_shown);
            let is_here = block.is_here && !is_removed || is_new(&letters);
            let behind = |b: &BlockId| 1 + goals.iter().position(|g| g.line.id == *b).expect("placed");
            let mut at = last.iter().chain(&last_here).map(behind).max().unwrap_or(0);
            if is_here && last.is_some() {
                let is_his = |g: &Goal| !self.at.contains_key(&g.line.id) && g.line.depth > block.line.depth;
                at += goals[at..].iter().take_while(|g| is_his(g)).count();
            }
            goals.insert(at, Goal { line: Line { id, depth: block.line.depth, letters }, is_here });
            placed.insert(id);
            last = Some(id);
            last_here = last.filter(|_| is_here).or(last_here);
        }
    }

    /// The block itself, or the one that its words stand in, if he has joined it to another. The head, if there is neither.
    pub(super) fn home_of(&self, block: BlockId, goals: &[Goal]) -> BlockId {
        if goals.iter().any(|g| g.line.id == block) {
            return block;
        }
        let words = self.block(block).into_iter().flat_map(|b| b.line.letters.iter().rev()).filter(|l| l.stands);
        let home = |l: &Letter| goals.iter().find(|g| g.is_here && g.line.letters.iter().any(|m| m.stamp == l.stamp));
        words.into_iter().find_map(home).unwrap_or(&goals[0]).line.id
    }

    /// An empty block he put beside one that we have emptied or put there: one is enough, or two Tines add one after the other.
    fn leave_one_empty(&self, his: &[Line], goals: &mut [Goal]) {
        let empty_there: HashSet<BlockId> = his.iter().filter(|l| l.letters.is_empty()).map(|l| l.id).collect();
        let here: Vec<usize> = (1..goals.len()).filter(|i| goals[*i].is_here).collect();
        let is_empty = |i: usize| !goals[i].line.letters.iter().any(|l| l.stands);
        let is_his = |i: usize| is_empty(i) && self.block(goals[i].line.id).is_none();
        let is_ours = |i: usize| {
            is_empty(i) && self.block(goals[i].line.id).is_some() && !empty_there.contains(&goals[i].line.id)
        };
        let pairs = here.windows(2).map(|p| (p[0], p[1]));
        let too_many =
            |(a, b)| if is_his(a) && is_ours(b) { Some(a) } else { Some(b).filter(|b| is_his(*b) && is_ours(a)) };
        let too_many: Vec<usize> = pairs.filter_map(too_many).collect();
        too_many.into_iter().for_each(|i| goals[i].is_here = false);
    }

    /// Under what he wrote stands what he wrote it under, also if we have removed that (C6).
    fn wake_above(&self, goals: &mut [Goal]) {
        for i in (1..goals.len()).rev() {
            let id = goals[i].line.id;
            let was_here = self.block(id).is_some_and(|b| b.is_here);
            if !goals[i].is_here || was_here {
                continue;
            }
            let mut depth = goals[i].line.depth;
            for above in goals[1..i].iter_mut().rev() {
                if above.line.depth < depth {
                    depth = above.line.depth;
                    above.is_here |= !self.elsewhere.contains(&above.line.id);
                }
            }
        }
    }

    /// Blocks that stand in another order than he had read.
    fn moved_here(&self) -> HashSet<BlockId> {
        let is_here = |id: &BlockId| self.block(*id).is_some_and(|b| b.is_here);
        let read: Vec<BlockId> = self.order_read.iter().copied().filter(is_here).collect();
        let numbers: HashMap<BlockId, u32> = read.iter().zip(0..).map(|(b, n)| (*b, n)).collect();
        let now: Vec<BlockId> =
            self.now.iter().map(|b| b.line.id).filter(|b| is_here(b) && self.blocks_read.contains_key(b)).collect();
        let number = |b: &BlockId| numbers.get(b).copied().unwrap_or(u32::MAX);
        let (a, b): (Vec<u32>, Vec<u32>) = (read.iter().map(number).collect(), now.iter().map(number).collect());
        let fixed: HashSet<usize> = common(&a, &b).into_iter().flat_map(|c| c.new..c.new + c.len).collect();
        now.iter().enumerate().filter(|(i, _)| !fixed.contains(i)).map(|(_, b)| *b).collect()
    }
}
