use std::collections::HashMap;
use std::hash::Hash;
use std::ops::Range;

/// A part of one row of things that stands in another row in place of a part of it; one of the two may be empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exchange {
    pub old: Range<usize>,
    pub new: Range<usize>,
}

/// In a long row, what occurs more often than this is not looked at first; it is still matched beside other things.
const COMMON: usize = 50;

/// What must be exchanged in `old` to get `new`; what is not named stands in both, in the same order. The longest
/// stretch that stands in both is matched first, then those before and behind it; of equal ones the first.
pub fn exchanges<T: Eq + Hash>(old: &[T], new: &[T]) -> Vec<Exchange> {
    let before = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let after = old[before..].iter().rev().zip(new[before..].iter().rev()).take_while(|(a, b)| a == b).count();
    let mut matches = vec![(0, 0, before)];
    find(old, new, before..old.len() - after, before..new.len() - after, &mut matches);
    matches.push((old.len() - after, new.len() - after, after));

    let mut found: Vec<Exchange> = Vec::new();
    let (mut a, mut b) = (0, 0);
    for (i, j, len) in matches {
        if a < i || b < j {
            found.push(Exchange { old: a..i, new: b..j });
        }
        (a, b) = (i + len, j + len);
    }
    found
}

/// All matches in their order.
fn find<T: Eq + Hash>(
    old: &[T],
    new: &[T],
    a: Range<usize>,
    b: Range<usize>,
    matches: &mut Vec<(usize, usize, usize)>,
) {
    let mut places: HashMap<&T, Vec<usize>> = HashMap::new();
    for j in b.clone() {
        places.entry(&new[j]).or_default().push(j);
    }
    if b.len() > 4 * COMMON {
        places.retain(|_, p| p.len() <= COMMON);
    }
    let mut waiting = vec![(a, b)];
    while let Some((a, b)) = waiting.pop() {
        let Some((i, j, len)) = longest(old, new, &a, &b, &places) else { continue };
        matches.push((i, j, len));
        waiting.push((i + len..a.end, j + len..b.end));
        waiting.push((a.start..i, b.start..j));
    }
    matches.sort_unstable();
}

fn longest<T: Eq + Hash>(
    old: &[T],
    new: &[T],
    a: &Range<usize>,
    b: &Range<usize>,
    places: &HashMap<&T, Vec<usize>>,
) -> Option<(usize, usize, usize)> {
    let mut best = (0, 0, 0);
    let mut ending: HashMap<usize, usize> = HashMap::new(); // how long a stretch ends at this place of `new`
    for i in a.clone() {
        let mut next = HashMap::new();
        for &j in places.get(&old[i]).into_iter().flatten().filter(|j| b.contains(j)) {
            let len = 1 + j.checked_sub(1).and_then(|p| ending.get(&p)).copied().unwrap_or(0);
            next.insert(j, len);
            if len > best.2 {
                best = (i + 1 - len, j + 1 - len, len);
            }
        }
        ending = next;
    }
    let (mut i, mut j, mut len) = best;
    if len == 0 {
        return None;
    }
    while i > a.start && j > b.start && old[i - 1] == new[j - 1] {
        (i, j, len) = (i - 1, j - 1, len + 1);
    }
    while i + len < a.end && j + len < b.end && old[i + len] == new[j + len] {
        len += 1;
    }
    Some((i, j, len))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(old: &str, new: &str) -> Vec<(String, String)> {
        let (a, b): (Vec<_>, Vec<_>) = (old.chars().collect(), new.chars().collect());
        exchanges(&a, &b).into_iter().map(|e| (a[e.old].iter().collect(), b[e.new].iter().collect())).collect()
    }

    #[test]
    fn what_differs() {
        assert!(told("abc", "abc").is_empty());
        assert_eq!(told("abcd", "axcd"), [("b".into(), "x".into())]);
        assert_eq!(told("abcdef", "abdefg"), [("c".into(), String::new()), (String::new(), "g".into())]);
        assert_eq!(told("", "ab"), [(String::new(), "ab".into())]);
    }

    #[test]
    fn exchanging_gives_the_new_row_also_in_long_rows_of_few_things() {
        let mut seed = 1u32;
        let mut row = |len: usize, sorts: u32| -> Vec<u32> {
            (0..len)
                .map(|_| {
                    seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                    (seed >> 16) % sorts
                })
                .collect()
        };
        for (n, m, sorts) in [(5, 6, 2), (30, 20, 4), (700, 900, 3), (2000, 2000, 1500)] {
            let (old, new) = (row(n, sorts), row(m, sorts));
            let mut made = Vec::new();
            let mut at = 0;
            for e in exchanges(&old, &new) {
                made.extend_from_slice(&old[at..e.old.start]);
                made.extend_from_slice(&new[e.new]);
                at = e.old.end;
            }
            made.extend_from_slice(&old[at..]);
            assert_eq!(made, new);
        }
    }
}
