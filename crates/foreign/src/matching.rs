//! What two rows of things have in common, in their order.
use std::collections::HashMap;
use std::ops::Range;

/// Things that stand in both rows, one behind the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Common {
    pub(crate) old: usize,
    pub(crate) new: usize,
    pub(crate) len: usize,
}

/// What stands between two common pieces, or before the first, or behind the last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Difference {
    pub(crate) old: Range<usize>,
    pub(crate) new: Range<usize>,
}

/// Above this many pairs of equal things looking at each takes too long, so first the rarest things are laid together.
const PAIRS: usize = 1_000_000;

/// The longest common piece, and so again before and behind it. (Of equal ones the first; Python's `difflib` does the
/// same.) In long rows that repeat a lot, first what stands there least often.
pub(crate) fn common(old: &[u32], new: &[u32]) -> Vec<Common> {
    common_by(old, new, |_| true)
}

/// The same, where only some of the old things count, as long as any are left; and of those first the ones that stand in each
/// row only once, so that what repeats doesn't part a thing from its place.
pub(crate) fn common_by(old: &[u32], new: &[u32], counts: impl Fn(usize) -> bool) -> Vec<Common> {
    let (here, there) = (places(old), places(new));
    let is_once = |i: usize| [&here, &there].iter().all(|row| row.get(&old[i]).is_some_and(|at| at.len() == 1));
    let weight = |i: usize| (usize::from(counts(i) && is_once(i)), usize::from(counts(i)));
    let mut found = Vec::new();
    let mut left = vec![(0..old.len(), 0..new.len())];
    while let Some((a, b)) = left.pop() {
        if a.is_empty() || b.is_empty() {
            continue;
        }
        let pieces = if pairs(&old[a.clone()], &new[b.clone()]) > PAIRS {
            rarest(old, new, &a, &b)
        } else {
            longest(old, new, &a, &b, weight).into_iter().collect()
        };
        let (mut i, mut j) = (a.start, b.start);
        for piece in &pieces {
            left.push((i..piece.old, j..piece.new));
            (i, j) = (piece.old + piece.len, piece.new + piece.len);
        }
        if !pieces.is_empty() {
            left.push((i..a.end, j..b.end));
        }
        found.extend(pieces);
    }
    found.sort_unstable_by_key(|c| c.old);
    found.dedup_by(|b, a| {
        let touches = (a.old + a.len, a.new + a.len) == (b.old, b.new);
        a.len += if touches { b.len } else { 0 };
        touches
    });
    found
}

/// The same from the end: of several equal things the last ones are the common ones.
pub(crate) fn common_from_the_end(old: &[u32], new: &[u32], counts: impl Fn(usize) -> bool) -> Vec<Common> {
    let turned = |row: &[u32]| row.iter().rev().copied().collect::<Vec<_>>();
    let mut found = common_by(&turned(old), &turned(new), |i| counts(old.len() - 1 - i));
    for c in &mut found {
        (c.old, c.new) = (old.len() - c.old - c.len, new.len() - c.new - c.len);
    }
    found.reverse();
    found
}

pub(crate) fn differences(common: &[Common], old: usize, new: usize) -> Vec<Difference> {
    let mut differences = Vec::new();
    let (mut i, mut j) = (0, 0);
    for c in common.iter().chain([&Common { old, new, len: 0 }]) {
        if i < c.old || j < c.new {
            differences.push(Difference { old: i..c.old, new: j..c.new });
        }
        (i, j) = (c.old + c.len, c.new + c.len);
    }
    differences
}

fn places(row: &[u32]) -> HashMap<u32, Vec<usize>> {
    let mut places: HashMap<u32, Vec<usize>> = HashMap::new();
    for (i, thing) in row.iter().enumerate() {
        places.entry(*thing).or_default().push(i);
    }
    places
}

fn pairs(old: &[u32], new: &[u32]) -> usize {
    if old.len().saturating_mul(new.len()) <= PAIRS {
        return 0;
    }
    let there = places(new);
    old.iter().filter_map(|t| there.get(t)).map(Vec::len).sum()
}

fn longest(
    old: &[u32],
    new: &[u32],
    a: &Range<usize>,
    b: &Range<usize>,
    weight: impl Fn(usize) -> (usize, usize),
) -> Option<Common> {
    let there = places(&new[b.clone()]);
    let (mut best, mut most) = (Common { old: 0, new: 0, len: 0 }, (0, 0));
    // how long the common piece is that ends with the old thing before, and there; and how much it weighs
    let mut before: HashMap<usize, (usize, (usize, usize))> = HashMap::new();
    for i in a.clone() {
        let mut now = HashMap::new();
        let (once, all) = weight(i);
        for &j in there.get(&old[i]).into_iter().flatten() {
            let (len, many): (usize, (usize, usize)) =
                j.checked_sub(1).and_then(|j| before.get(&j)).copied().unwrap_or_default();
            let (len, many) = (len + 1, (many.0 + once, many.1 + all));
            now.insert(j, (len, many));
            if (many, len) > (most, best.len) {
                most = many;
                best = Common { old: i + 1 - len, new: b.start + j + 1 - len, len };
            }
        }
        before = now;
    }
    (best.len > 0).then_some(best)
}

/// The things that stand least often in both rows, and if there are any equally often in each: the first with the first, and
/// so on.
fn rarest(old: &[u32], new: &[u32], a: &Range<usize>, b: &Range<usize>) -> Vec<Common> {
    let (here, there) = (places(&old[a.clone()]), places(&new[b.clone()]));
    let both = here.iter().filter_map(|(thing, at)| Some((at, there.get(thing)?)));
    let often = |(x, y): (&Vec<usize>, &Vec<usize>)| (x.len() != y.len(), x.len().max(y.len()));
    let Some(least) = both.clone().map(often).min() else { return vec![] };
    let least = both.filter(|at| often(*at) == least).flat_map(|(x, y)| x.iter().zip(y));
    let mut pairs: Vec<(usize, usize)> = least.map(|(i, j)| (a.start + i, b.start + j)).collect();
    pairs.sort_unstable();
    in_order(&pairs).into_iter().map(|i| Common { old: pairs[i].0, new: pairs[i].1, len: 1 }).collect()
}

/// The longest row of pairs in which the second numbers grow too.
fn in_order(pairs: &[(usize, usize)]) -> Vec<usize> {
    let mut ends: Vec<usize> = Vec::new(); // the pair with which a row of this length ends lowest
    let mut before: Vec<Option<usize>> = Vec::new();
    for (i, pair) in pairs.iter().enumerate() {
        let len = ends.partition_point(|e| pairs[*e].1 < pair.1);
        before.push(len.checked_sub(1).map(|l| ends[l]));
        if len == ends.len() { ends.push(i) } else { ends[len] = i }
    }
    let mut row: Vec<usize> = std::iter::successors(ends.last().copied(), |i| before[*i]).collect();
    row.reverse();
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(text: &str) -> Vec<u32> {
        text.chars().map(u32::from).collect()
    }
    fn kept(text: &str, common: &[Common]) -> String {
        let text: Vec<char> = text.chars().collect();
        common.iter().map(|c| text[c.old..c.old + c.len].iter().collect::<String>()).collect::<Vec<_>>().join("|")
    }

    #[test]
    fn what_two_rows_share() {
        for (a, b, from_start, from_end) in [
            ("abcd", "abxcd", "ab|cd", "ab|cd"),
            ("aa", "aaa", "aa", "aa"),
            ("xabcy", "abcxy", "abc|y", "abc|y"),
            ("", "a", "", ""),
        ] {
            assert_eq!(kept(a, &common(&row(a), &row(b))), from_start);
            assert_eq!(kept(a, &common_from_the_end(&row(a), &row(b), |_| true)), from_end);
        }
        assert_eq!(common(&row("aa"), &row("aaa"))[0].new, 0);
        assert_eq!(common_from_the_end(&row("aa"), &row("aaa"), |_| true)[0].new, 1);
    }

    #[test]
    fn long_rows_with_many_blanks() {
        let old: Vec<u32> = (0..40_000).map(|i| if i % 2 == 0 { 0 } else { i }).collect();
        let new: Vec<u32> = old.iter().map(|t| if t % 14 == 1 { t + 50_000 } else { *t }).collect();
        let found = common(&old, &new);
        assert!(found.iter().all(|c| old[c.old..c.old + c.len] == new[c.new..c.new + c.len]));
        assert!(found.iter().map(|c| c.len).sum::<usize>() > 37_000);
    }

    /// Nothing stands there only once: still all is common but the few that are not.
    #[test]
    fn long_rows_in_which_everything_repeats() {
        let same = vec![7; 3000];
        let kinds: Vec<u32> = (0..3000).map(|i: u32| i.wrapping_mul(2_654_435_761) >> 29).collect();
        for row in [&same, &kinds] {
            for (at, gone) in [(10, 0), (1500, 1), (2990, 3)] {
                let mut new = row.clone();
                new.splice(at..at + gone, [50, 51]);
                new.insert(700, 52);
                let common: usize = common(row, &new).iter().map(|c| c.len).sum();
                assert!(common + 40 >= row.len(), "{common} of {} are common", row.len());
            }
        }
    }
}
