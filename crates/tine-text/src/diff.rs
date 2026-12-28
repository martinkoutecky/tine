//! The one diff of the join: of the blocks of a page, and of the words of a block.
use std::rc::Rc;

/// Past this many differences the middle counts as all new; the pairs are still true.
const FAR: isize = 1000;

/// Equal things in a row, and those before them.
struct Run(usize, usize, usize, Option<Rc<Run>>);

/// For each thing of `a`, the equal one of `b` that it is: a shortest edit (Myers). Looks from the end, so that a new
/// line is "line end, line" and not "line, line end". O((a + b) · differences).
pub(crate) fn kept<T: PartialEq>(a: &[T], b: &[T]) -> Vec<Option<usize>> {
    let same = |(x, y): &(&T, &T)| x == y;
    let end = (a.iter().rev().zip(b.iter().rev()))
        .take_while(same)
        .count();
    let (n, m) = (a.len() - end, b.len() - end);
    // The equal start is paired here: `myers` can pair it otherwise where things repeat, and past `FAR` not at all.
    let top = a[..n].iter().zip(&b[..m]).take_while(same).count();
    let mut out = vec![None; a.len()];
    (0..top).for_each(|i| out[i] = Some(i));
    (n..a.len()).for_each(|i| out[i] = Some(i - n + m));
    let mut run = myers(n - top, m - top, |x, y| a[n - 1 - x] == b[m - 1 - y]);
    while let Some(Run(x, y, len, before)) = run.as_deref() {
        (0..*len).for_each(|k| out[n - 1 - x - k] = Some(m - 1 - y - k));
        run = before.clone();
    }
    out
}

fn myers(n: usize, m: usize, same: impl Fn(usize, usize) -> bool) -> Option<Rc<Run>> {
    let bound = FAR.min((n + m) as isize);
    let at = |k: isize| (k + bound + 1) as usize;
    let mut far = vec![(0, None); 2 * bound as usize + 3];
    for d in 0..=bound {
        for k in (-d..=d).step_by(2) {
            let down = k == -d || k != d && far[at(k - 1)].0 < far[at(k + 1)].0;
            let (from, mut runs) = far[at(if down { k + 1 } else { k - 1 })].clone();
            let x = from + usize::from(!down);
            let y = (x as isize - k) as usize;
            let equal = (x..n).zip(y..m).take_while(|(x, y)| same(*x, *y));
            let len = equal.count();
            if len > 0 {
                runs = Some(Rc::new(Run(x, y, len, runs)));
            }
            if x + len >= n && y + len >= m {
                return runs;
            }
            far[at(k)] = (x + len, runs);
        }
    }
    None
}
