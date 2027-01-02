//! Many letters are looked for in one block: it is gone through once, and not for each.
use crate::{Block, Run};

/// So few are looked for one after the other.
const FEW: usize = 4;

/// The way from a stamp to its stretch.
pub(crate) struct Seek<'a> {
    block: &'a Block,
    /// The numbers of the stretches in the order of their stamps; `None`: each is asked.
    in_order: Option<Vec<usize>>,
}

impl<'a> Seek<'a> {
    /// `times`: for so many runs.
    pub(crate) fn of(block: &'a Block, times: usize) -> Self {
        let runs = |i: usize| block.stretches()[i].run;
        let in_order = (times > FEW).then(|| {
            let mut order: Vec<usize> = (0..block.stretches().len()).collect();
            order.sort_by_key(|i| runs(*i).first);
            order
        });
        // no letter stands in two places; if one did, both are to be found
        let is_apart = |order: &Vec<usize>| order.windows(2).all(|two| runs(two[0]).end() <= runs(two[1]).first);
        Seek { block, in_order: in_order.filter(is_apart) }
    }

    /// The stretches with letters of this run, in the order of the block, and which letters.
    pub(crate) fn parts(&self, run: Run) -> Vec<(usize, Run)> {
        let common = |i: usize| Some((i, run.common(self.block.stretches()[i].run)?));
        let Some(order) = &self.in_order else {
            return (0..self.block.stretches().len()).filter_map(common).collect();
        };
        let from = order.partition_point(|i| self.block.stretches()[*i].run.end() <= run.first);
        let mut parts: Vec<_> = order[from..].iter().map_while(|i| common(*i)).collect();
        parts.sort_unstable_by_key(|part| part.0);
        parts
    }
}

/// The same letters, each once, in the order of their stamps.
pub(crate) fn in_order(runs: &[Run]) -> Vec<Run> {
    let mut all: Vec<Run> = runs.iter().filter(|r| r.len > 0).copied().collect();
    all.sort_unstable_by_key(|r| r.first);
    all.dedup_by(|b, a| {
        let touch = b.first <= a.end();
        if touch {
            a.len = a.end().max(b.end()).since(a.first);
        }
        touch
    });
    all
}
