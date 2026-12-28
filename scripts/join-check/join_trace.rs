//! For the kit only (feature `trace`): what the diff chose and what the parser answered, for the comparison with Lean.
use std::cell::RefCell;

#[derive(Default, Clone)]
pub struct Words {
    pub texts: [String; 3],
    pub words: [Vec<String>; 3],
    pub kept: [Vec<Option<usize>>; 2],
    pub joined: Option<Vec<String>>,
    /// The parser reads them so.
    pub right: bool,
}
#[derive(Default, Clone)]
pub struct Seen {
    /// The older page, for one that was begun in two places.
    pub old: Vec<(usize, String)>,
    /// For each side: the block each old one is now, and whether the side wrote under each of its blocks.
    pub sides: Vec<(Vec<Option<usize>>, Vec<bool>)>,
    pub joins: Vec<Words>,
    pub out: Vec<(usize, String, Option<String>, bool)>,
    /// The block of each side that each of `out` is.
    pub at: Vec<[Option<usize>; 2]>,
}
thread_local! {
    pub static SEEN: RefCell<Seen> = RefCell::default();
    static KEPT: RefCell<[Vec<Option<usize>>; 2]> = RefCell::default();
}

pub(crate) fn old<'a>(page: impl Iterator<Item = (usize, &'a str)>) {
    SEEN.set(Seen { old: page.map(|(d, r)| (d, r.to_owned())).collect(), ..Seen::default() });
}
/// `last`: the pairs that hold, not those of one page alone.
pub(crate) fn side(last: bool, now: &[Option<usize>], under: &[bool]) {
    SEEN.with_borrow_mut(|s| s.sides.extend(last.then(|| (now.to_vec(), under.to_vec()))));
}
pub(crate) fn kept(m: &[Option<usize>], t: &[Option<usize>]) {
    KEPT.set([m.to_vec(), t.to_vec()]);
}
pub(crate) fn words(texts: [&str; 3], words: [&[&str]; 3], joined: Option<&[&str]>) {
    let own = |w: &[&str]| w.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let one = Words { texts: texts.map(str::to_owned), words: words.map(own), kept: KEPT.take(), joined: joined.map(own), right: false };
    SEEN.with_borrow_mut(|s| s.joins.push(one));
}
pub(crate) fn reads(right: bool) {
    SEEN.with_borrow_mut(|s| s.joins.last_mut().unwrap().right = right);
}
pub(crate) fn out<'a>(blocks: impl Iterator<Item = (usize, &'a str, Option<&'a str>, bool, [Option<usize>; 2])>) {
    let (blocks, at) = blocks.map(|(d, r, s, l, at)| ((d, r.to_owned(), s.map(str::to_owned), l), at)).unzip();
    SEEN.with_borrow_mut(|s| (s.out, s.at) = (blocks, at));
}
/// BREAK=name breaks one rule, to see that the comparison notices it.
pub fn broken(name: &str) -> bool {
    static NAME: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    NAME.get_or_init(|| std::env::var("BREAK").ok()).as_deref() == Some(name)
}
pub fn split(raw: &str, org: bool) -> Vec<String> {
    crate::join::Read::new(raw, org).words.iter().map(|w| w.to_string()).collect()
}
/// The other way to say what both wrote alike: only what is the same at the start and at the end.
pub(crate) fn ends<T: PartialEq>(a: &[T], b: &[T]) -> Vec<Option<usize>> {
    let top = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let end = a[top..].iter().rev().zip(b[top..].iter().rev()).take_while(|(x, y)| x == y).count();
    (0..a.len()).map(|k| if k < top { Some(k) } else { (k >= a.len() - end).then(|| k + b.len() - a.len()) }).collect()
}
