//! One diff for the join of a page ([`crate::join`]): of its blocks, and of the words inside a block.

use std::collections::HashMap;
use std::hash::Hash;

/// Past this many differences the rest of the middle counts as all new; the result is still a valid script.
const FAR: usize = 2048;

/// Numbers for the things of `list`, so that a diff compares numbers.
pub(crate) fn numbers<T: Hash + Eq + Copy>(names: &mut HashMap<T, u32>, list: &[T]) -> Vec<u32> {
    list.iter()
        .map(|x| {
            let next = names.len() as u32;
            *names.entry(*x).or_insert(next)
        })
        .collect()
}

/// The equal pairs of a shortest edit from `a` to `b` (Myers), in order, and whether it was found within [`FAR`]
/// differences: past it only the common start and end are paired. O((a + b) · differences).
pub(crate) fn pairs<T: PartialEq>(a: &[T], b: &[T]) -> (Vec<(usize, usize)>, bool) {
    let top = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (a1, b1) = (&a[top..], &b[top..]);
    let same_end = |(x, y): &(&T, &T)| x == y;
    let end = (a1.iter().rev().zip(b1.iter().rev()))
        .take_while(same_end)
        .count();
    let (a1, b1) = (&a1[..a1.len() - end], &b1[..b1.len() - end]);
    let middle = myers(a1, b1);
    let found = middle.is_some();
    let mut out: Vec<_> = (0..top).map(|i| (i, i)).collect();
    out.extend((middle.into_iter().flatten()).map(|(i, j)| (i + top, j + top)));
    out.extend((0..end).rev().map(|k| (a.len() - 1 - k, b.len() - 1 - k)));
    (out, found)
}

/// The equal pairs, if at most [`FAR`] things go and come.
fn myers<T: PartialEq>(a: &[T], b: &[T]) -> Option<Vec<(usize, usize)>> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    if n == 0 || m == 0 {
        return Some(Vec::new());
    }
    let bound = ((n + m) as usize).min(FAR);
    let at = |k: isize| (k + bound as isize + 1) as usize;
    let (mut v, mut trace) = (vec![0isize; 2 * bound + 3], Vec::new());
    for d in 0..=bound as isize {
        // `trace[d]` holds the row before step d for k in -d..=d.
        trace.push(v[at(-d)..=at(d)].to_vec());
        for k in (-d..=d).step_by(2) {
            let down = k == -d || k != d && v[at(k - 1)] < v[at(k + 1)];
            let mut x = if down { v[at(k + 1)] } else { v[at(k - 1)] + 1 };
            while x < n && x - k < m && a[x as usize] == b[(x - k) as usize] {
                x += 1;
            }
            v[at(k)] = x;
            if x >= n && x - k >= m {
                return Some(back(&trace, n, m));
            }
        }
    }
    None
}

/// The way `trace` came to `(x, y)`, as its equal pairs.
fn back(trace: &[Vec<isize>], mut x: isize, mut y: isize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for d in (0..trace.len() as isize).rev() {
        let v = |k: isize| trace[d as usize][(k + d) as usize];
        let k = x - y;
        // Where the step before came from, and where it landed.
        let (from, to) = if d == 0 {
            ((0, 0), (0, 0))
        } else if k == -d || k != d && v(k - 1) < v(k + 1) {
            let from = (v(k + 1), v(k + 1) - k - 1);
            (from, (from.0, from.1 + 1))
        } else {
            let from = (v(k - 1), v(k - 1) - k + 1);
            (from, (from.0 + 1, from.1))
        };
        while x > to.0 && y > to.1 {
            (x, y) = (x - 1, y - 1);
            out.push((x as usize, y as usize));
        }
        (x, y) = from;
    }
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::pairs;

    /// Against the longest common subsequence of every pair of short lists.
    #[test]
    fn a_shortest_edit_of_all_short_lists() {
        let mut lists = vec![vec![]];
        for _ in 0..5 {
            for list in lists.clone() {
                for x in 0..3u8 {
                    lists.push([list.clone(), vec![x]].concat());
                }
            }
            lists.sort();
            lists.dedup();
        }
        let common = |a: &[u8], b: &[u8]| {
            let mut row = vec![0; b.len() + 1];
            for x in a {
                let mut before = 0;
                for (j, y) in b.iter().enumerate() {
                    let up = row[j + 1];
                    row[j + 1] = if x == y { before + 1 } else { up.max(row[j]) };
                    before = up;
                }
            }
            row[b.len()]
        };
        for a in &lists {
            for b in &lists {
                let (pairs, found) = pairs(a, b);
                assert!(found);
                assert!(pairs.iter().all(|(i, j)| a[*i] == b[*j]), "{a:?} {b:?}");
                assert!(pairs.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1));
                assert_eq!(pairs.len(), common(a, b), "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn past_the_limit_only_the_ends_are_paired() {
        let a: Vec<u32> = (0..3000).collect();
        let b: Vec<u32> = [0].into_iter().chain(5000..8000).chain([2999]).collect();
        assert_eq!(pairs(&a, &b), (vec![(0, 0), (2999, 3001)], false));
    }
}
