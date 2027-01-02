//! The page is the file, and on it again what its writer had not seen (T7).
mod order;
mod texts;
mod wordings;

use crate::Seen;
use crate::adopt::{Adopted, adopted};
use crate::line::{Letter, Line};
use crate::read::Reading;
use crate::runs::RunSet;
use crate::words::{Clashes, Deciding, His, Now, Read, Word};
use rules::{Block, BlockId, Run, Stamp, Stamps, Standing};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

/// What a block of the page is to be.
#[derive(Clone, Debug)]
pub(crate) struct Goal {
    pub(crate) line: Line,
    pub(crate) is_here: bool,
}

pub(crate) struct Joined {
    pub(crate) goals: Vec<Goal>,
    pub(crate) base: Vec<Line>,
    /// Lines of his that are a second wording and still have to be put behind this block of ours.
    pub(crate) two_wordings: Vec<(BlockId, BlockId)>,
    /// He removed these, but they had changed; or we did, and he had changed them.
    pub(crate) stayed: Vec<BlockId>,
    /// Words of ours that he had not seen, and that a stale file lacks.
    pub(crate) put_back: bool,
}

/// Letters of the version read that the page has forgotten since: they stand where they stood, taken away, and what is ours
/// in their place before them.
fn remember_what_went(now: &mut [Now], read: &[Line]) {
    let there: HashSet<Stamp> = now.iter().flat_map(|b| &b.line.letters).map(|l| l.stamp).collect();
    let at: HashMap<BlockId, usize> = now.iter().enumerate().map(|(i, b)| (b.line.id, i)).collect();
    for line in read {
        let Some(block) = at.get(&line.id).map(|i| &mut now[*i].line) else { continue };
        let known: HashSet<Stamp> = line.letters.iter().map(|l| l.stamp).collect();
        let mut from = 0;
        for piece in line.letters.chunk_by(|a, b| there.contains(&a.stamp) == there.contains(&b.stamp)) {
            if there.contains(&piece[0].stamp) {
                let last = piece[piece.len() - 1].stamp;
                from = block.letters.iter().position(|l| l.stamp == last).map_or(from, |i| i + 1);
                continue;
            }
            let ours = &block.letters[from..];
            let is_in_place = |l: &&Letter| !known.contains(&l.stamp) && !l.is_blank();
            from += ours.iter().take_while(is_in_place).count();
            block.letters.splice(from..from, piece.iter().map(|l| Letter { stands: false, ..*l }));
            from += piece.len();
        }
    }
}

struct Joining {
    now: Vec<Now>,
    at: HashMap<BlockId, usize>,
    read: Read,
    /// What he can take away.
    blocks_read: BTreeMap<BlockId, Line>,
    /// What he read, in its order.
    order_read: Vec<BlockId>,
    /// Blocks that are on other pages now.
    elsewhere: HashSet<BlockId>,
}

pub(crate) fn join(seen: &Seen, reading: &Reading, stamps: &mut Stamps) -> Joined {
    let row: Vec<Arc<Block>> = reading.row.iter().map(Line::block).collect();
    let mut adopted = adopted(&row, seen.new);
    let mut joining = Joining::new(seen, reading);
    joining.leave_what_went_to_other_pages(seen, &mut adopted);
    joining.know_ours_behind_an_empty_one(seen, &mut adopted.row);
    joining.know_ours_in_the_place_of_another(seen, &mut adopted);
    let stayed = joining.what_stays(&adopted.row);
    let deciding = Deciding::of(&mut joining.now, &joining.at, &joining.read);
    let (his, clashes) = deciding.decide(adopted, &stayed, stamps);
    joining.finish(his, &stayed, &clashes, reading, stamps)
}

impl Joining {
    fn new(seen: &Seen, reading: &Reading) -> Self {
        let read = Read::of(&reading.row);
        let on_page = seen.page.row().iter().filter(|b| !matches!(b.standing, Standing::Moved(_)));
        let new = |b: &Arc<Block>| Now { line: Line::all(b), is_here: b.is_here(), words: vec![] };
        let mut now: Vec<Now> = on_page.map(new).collect();
        remember_what_went(&mut now, &reading.row);
        now.iter_mut().for_each(|b| b.words = read.words_of(&b.line));
        let blocks_read: BTreeMap<BlockId, Line> = reading.row.iter().map(|l| (l.id, l.clone())).collect();
        Joining {
            at: now.iter().enumerate().map(|(i, b)| (b.line.id, i)).collect(),
            now,
            read,
            blocks_read,
            order_read: reading.row.iter().map(|l| l.id).collect(),
            elsewhere: HashSet::new(),
        }
    }

    /// A block that was moved to another page is not taken for new because he still has it; if he has changed it, what he
    /// wrote is a block of its own here.
    fn leave_what_went_to_other_pages(&mut self, seen: &Seen, his: &mut Adopted) {
        let went = seen.page.row().iter().filter(|b| matches!(b.standing, Standing::Moved(_)));
        self.elsewhere = went.map(|b| b.id).collect();
        for (i, (line, new)) in his.row.iter_mut().zip(seen.new).enumerate() {
            let read = self.blocks_read.get(&line.id).filter(|_| self.elsewhere.contains(&line.id));
            if read.is_some_and(|b| b.text() != new.text()) {
                *line = Line::seen(new);
                his.exchanged.retain(|e| e.line != i);
            }
        }
    }

    /// An empty block is nobody's: if we have written into it, and he has our line beside an empty one, ours is the one with the
    /// words.
    fn know_ours_behind_an_empty_one(&self, seen: &Seen, his: &mut [Line]) {
        for i in 1..his.len() {
            let ours = self.block(his[i].id).filter(|b| b.is_here && his[i].letters.is_empty()).map(|b| b.line.text());
            let Some(ours) = ours.filter(|t| !t.trim().is_empty()) else { continue };
            let is_ours = |k: &usize| self.block(his[*k].id).is_none() && his[*k].text() == ours;
            if let Some(k) = [i - 1, i + 1].into_iter().filter(|k| *k > 0 && *k < his.len()).find(is_ours) {
                his[k].id = std::mem::replace(&mut his[i].id, seen.new[i].id);
            }
        }
    }

    /// If nothing is left of a block, and in its place stands a line that we have typed beside it, then he has that line of
    /// ours and has taken the block away.
    fn know_ours_in_the_place_of_another(&self, seen: &Seen, his: &mut Adopted) {
        let mut known: HashSet<BlockId> = his.row.iter().map(|l| l.id).collect();
        for (i, line) in his.row.iter_mut().enumerate().skip(1).filter(|(_, l)| l.has_ink()) {
            let (Some(read), Some(at)) = (self.blocks_read.get(&line.id), self.at.get(&line.id).copied()) else {
                continue;
            };
            let is_left = |l: &Letter| !l.is_blank() && read.letters.iter().any(|r| r.stamp == l.stamp);
            let text = line.text();
            if line.letters.iter().any(is_left) || self.now[at].line.text() == text {
                continue;
            }
            let is_it = |b: &Now| b.words.iter().all(Word::is_new) && b.line.text() == text;
            let is_ours = |b: &&Now| !b.is_here || !self.blocks_read.contains_key(&b.line.id);
            // one above and one below say the same: either will do
            let above = self.now[1.min(at)..at].iter().rev().take_while(is_ours);
            let mut beside = above.chain(self.now[at + 1..].iter().take_while(is_ours)).filter(|b| b.is_here);
            if let Some(ours) = beside.find(|b| is_it(b) && !known.contains(&b.line.id)) {
                *line = Line { id: ours.line.id, ..Line::seen(&seen.new[i]) };
                known.insert(line.id);
                his.exchanged.retain(|e| e.line != i);
            }
        }
    }

    fn block(&self, id: BlockId) -> Option<&Now> {
        self.at.get(&id).map(|i| &self.now[*i])
    }

    fn finish(
        self,
        his: Vec<His>,
        stayed: &BTreeSet<BlockId>,
        clashes: &Clashes,
        reading: &Reading,
        stamps: &mut Stamps,
    ) -> Joined {
        let in_file = RunSet::of(his.iter().flat_map(|h| &h.line.letters).map(|l| Run::new(l.stamp, 1)));
        let is_back = |l: &Letter| l.stands && reading.unread.holds(l.stamp) && !in_file.holds(l.stamp);
        let ink = |l: &&Letter| !l.is_blank();
        let here = self.now.iter().filter(|b| b.is_here).flat_map(|b| &b.words).flat_map(|w| &w.letters);
        let put_back = here.filter(ink).any(is_back);
        let texts = self.texts(&his, stayed, clashes, stamps);
        let base: Vec<Line> = his.into_iter().map(|h| h.line).collect();
        let goals = self.in_order(&base, texts, stayed);
        let back = goals.iter().filter(|g| g.is_here && self.is_gone_by_us_whole(g.line.id)).map(|g| g.line.id);
        // of what he had not seen he has removed nothing
        let has_seen = |b: &&BlockId| self.blocks_read.get(b).is_some_and(|l| l.letters.iter().any(|l| ink(&l)));
        let stayed = stayed.iter().filter(has_seen).copied().chain(back).collect();
        let clashing = base.iter().filter_map(|l| Some((l.id, *clashes.get(&l.id)?)));
        let two_wordings = clashing.map(|(line, ours)| (line, self.home_of(ours, &goals))).collect();
        Joined { goals, base, two_wordings, stayed, put_back }
    }

    /// The blocks he removed that were changed since, or have something under them that he had not seen; with all above
    /// them (C6).
    fn what_stays(&self, his: &[Line]) -> BTreeSet<BlockId> {
        let there: HashSet<BlockId> = his.iter().map(|l| l.id).collect();
        let in_file = RunSet::of(his.iter().flat_map(|l| &l.letters).map(|l| Run::new(l.stamp, 1)));
        // of a block he has joined to another its letters stand there
        let is_removed = |id: BlockId| {
            let read = self.blocks_read.get(&id);
            read.is_some_and(|b| !there.contains(&id) && !b.letters.iter().any(|l| in_file.holds(l.stamp)))
        };
        let here: Vec<&Now> = self.now.iter().filter(|b| b.is_here).collect();
        let mut stay = BTreeSet::new();
        for (i, block) in here.iter().enumerate() {
            let id = block.line.id;
            if is_removed(id) {
                let read = self.blocks_read[&id].letters.iter().map(|l| l.stamp);
                if !block.line.letters.iter().filter(|l| l.stands).map(|l| l.stamp).eq(read) {
                    stay.insert(id);
                }
            }
            if !self.blocks_read.contains_key(&id) || stay.contains(&id) {
                let mut depth = block.line.depth;
                for above in here[..i].iter().rev() {
                    if above.line.depth < depth {
                        depth = above.line.depth;
                        if is_removed(above.line.id) {
                            stay.insert(above.line.id);
                        }
                    }
                }
            }
        }
        stay
    }

    /// He had seen this block, and we have taken it away since, or joined it to another.
    fn is_gone_by_us_whole(&self, block: BlockId) -> bool {
        self.blocks_read.contains_key(&block) && !self.block(block).is_some_and(|b| b.is_here)
    }
}
