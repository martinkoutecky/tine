use rules::{Block, Run, Stamp};
use std::sync::Arc;

/// A set of letters, kept as runs in their order.
#[derive(Clone, Debug, Default)]
pub(crate) struct RunSet(Vec<Run>);

impl RunSet {
    pub(crate) fn of(runs: impl IntoIterator<Item = Run>) -> Self {
        let mut all: Vec<Run> = runs.into_iter().filter(|r| r.len > 0).collect();
        all.sort_unstable_by_key(|r| r.first);
        all.dedup_by(|b, a| {
            let touches = b.first <= end(*a);
            if touches && end(*b) > end(*a) {
                *a = between(a.first, end(*b));
            }
            touches
        });
        RunSet(all)
    }

    /// The letters one sees in a row.
    pub(crate) fn seen_in(row: &[Arc<Block>]) -> Self {
        let here = row.iter().filter(|b| b.is_here());
        RunSet::of(here.flat_map(|b| b.letters(0..b.text().len())))
    }

    pub(crate) fn holds(&self, letter: Stamp) -> bool {
        let i = self.0.partition_point(|r| r.first <= letter);
        i > 0 && self.0[i - 1].holds(letter)
    }

    /// Is any letter of the run in it?
    pub(crate) fn meets(&self, run: Run) -> bool {
        let i = self.0.partition_point(|r| end(*r) <= run.first);
        self.0.get(i).is_some_and(|r| r.first < end(run))
    }

    pub(crate) fn meets_any(&self, other: &RunSet) -> bool {
        self.0.iter().any(|run| other.meets(*run))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn with(&self, other: &RunSet) -> RunSet {
        if other.is_empty() {
            return self.clone();
        }
        RunSet::of(self.0.iter().chain(&other.0).copied())
    }

    pub(crate) fn without(&self, other: &RunSet) -> RunSet {
        let mut left = Vec::with_capacity(self.0.len());
        let mut i = 0;
        for run in &self.0 {
            let (mut from, to) = (run.first, end(*run));
            while other.0.get(i).is_some_and(|o| end(*o) <= from) {
                i += 1;
            }
            let mut k = i;
            while let Some(o) = other.0.get(k).filter(|o| o.first < to) {
                if from < o.first {
                    left.push(between(from, o.first));
                }
                from = from.max(end(*o));
                k += 1;
            }
            if from < to {
                left.push(between(from, to));
            }
        }
        RunSet(left)
    }

    pub(crate) fn all<'a>(sets: impl IntoIterator<Item = &'a RunSet>) -> RunSet {
        RunSet::of(sets.into_iter().flat_map(|set| &set.0).copied())
    }

    pub(crate) fn filter(&self, is_wanted: impl Fn(Stamp) -> bool) -> RunSet {
        RunSet(self.0.iter().copied().filter(|r| is_wanted(r.first)).collect())
    }
}

fn end(run: Run) -> Stamp {
    run.first.plus(run.len)
}

/// Both of one writer.
fn between(from: Stamp, to: Stamp) -> Run {
    Run::new(from, to.since(from))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(runs: &[(u32, u32)]) -> RunSet {
        RunSet::of(runs.iter().map(|(from, to)| Run::new(Stamp::new(1, *from), to - from)))
    }

    #[test]
    fn sets_of_letters() {
        let all = set(&[(5, 8), (0, 3), (3, 4), (10, 20)]);
        assert_eq!(all.0.len(), 3);
        for (less, left) in [
            (set(&[(1, 2)]), set(&[(0, 1), (2, 4), (5, 8), (10, 20)])),
            (set(&[(0, 6), (12, 13), (15, 30)]), set(&[(6, 8), (10, 12), (13, 15)])),
            (set(&[]), all.clone()),
            (all.clone(), set(&[])),
        ] {
            assert_eq!(all.without(&less).0, left.0);
            assert_eq!(left.with(&less).without(&left).0, less.without(&left).0);
        }
        assert!(all.holds(Stamp::new(1, 7)) && !all.holds(Stamp::new(1, 8)) && !all.holds(Stamp::new(2, 7)));
    }
}
