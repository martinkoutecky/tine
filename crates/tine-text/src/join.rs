//! The join of a page: a text that was typed on an older text of the page, and the text the page has now, made one page
//! with both changes. Every step is the rule proved in `docs/block-text-model/lean/Join.lean`, under the same names;
//! `scripts/check-join.sh` compares the two.
//!
//! A page is the text before its first bullet, which is no block of the list, and its blocks. "Mine" is what the user
//! typed, "theirs" what the page has got meanwhile.
//!
//! Cost: O(bytes) to name the blocks and one diff of them; the parser reads only blocks that differ between the texts.

use crate::diff::{numbers, pairs};
use crate::{DocBlock, Document};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;

#[cfg(test)]
mod page_tests;
mod parts;
#[cfg(test)]
mod rule_tests;
use parts::{Leaf, Said, Thing};

/// A page with both changes.
#[derive(Debug, Default)]
pub struct Joined {
    pub document: Document,
    /// For each block in document order, the block of the user's page it is.
    pub mine: Vec<Option<usize>>,
    /// Or the one of the page's text it is.
    pub theirs: Vec<Option<usize>>,
    /// The blocks that stand in both versions, in document order: the user's (None: the text before the first bullet) and
    /// the other one.
    pub twice: Vec<(Option<usize>, usize)>,
}

/// `mine`, typed on `old`, and `theirs`, the page's text now, as one page. Without `old` the two were begun in two places:
/// what stands in both stands once, and everything else of both stays.
pub fn join_page(old: Option<&Document>, mine: &Document, theirs: &Document) -> Joined {
    let org = theirs.org;
    let first = |page: &'_ Document| page.pre_block.clone().unwrap_or_default();
    let (old_first, my_first, their_first) = (old.map(first), first(mine), first(theirs));
    let leaf = |raw| Leaf::new(raw, org, true);
    let old_leaf = leaf(old_first.as_deref().unwrap_or_default());
    let (my_leaf, their_leaf) = (leaf(&my_first), leaf(&their_first));
    let (first, second) = join_first(&old_leaf, &my_leaf, &their_leaf);
    let pages = [old, Some(mine), Some(theirs)]
        .map(|page| page.map_or_else(Vec::new, |page| flat(page, org)));
    let [o, m, t] = [&pages[0], &pages[1], &pages[2]].map(|page| blocks(page));
    let blocks = if old.is_some() {
        join(&o, &m, &t)
    } else {
        begun_twice(&m, &t)
    };
    let second = second.map(|raw| Out {
        depth: 1,
        raw: Cow::Owned(raw),
        is: Is::Copy(None),
        own: false,
    });
    written(org, first, second.into_iter().chain(blocks).collect())
}

/// The blocks of a page in document order, with their depth.
fn flat(page: &Document, org: bool) -> Vec<(usize, Leaf<'_>)> {
    let mut out = Vec::new();
    let mut open: Vec<_> = page.roots.iter().rev().map(|b| (1, b)).collect();
    while let Some((depth, block)) = open.pop() {
        out.push((depth, Leaf::new(block.raw(), org, false)));
        open.extend(block.children.iter().rev().map(|b| (depth + 1, b)));
    }
    out
}

fn blocks<'a>(page: &'a [(usize, Leaf<'a>)]) -> Vec<Block<'a>> {
    (page.iter())
        .map(|(depth, leaf)| Block {
            depth: *depth,
            leaf,
        })
        .collect()
}

fn written(org: bool, first: String, blocks: Vec<Out>) -> Joined {
    #[cfg(test)]
    rule_tests::page(org, &first, &blocks);
    let mut joined = Joined::default();
    joined.document.org = org;
    joined.document.pre_block = Some(first).filter(|first| !first.is_empty());
    let mut stands = HashMap::new();
    for (at, out) in blocks.iter().enumerate() {
        if let Is::Mine(mine) = out.is {
            stands.insert(mine, at);
        }
    }
    let mut open: Vec<(usize, DocBlock)> = Vec::new();
    let roots = &mut joined.document.roots;
    let mut close = |open: &mut Vec<(usize, DocBlock)>, depth| {
        while open.last().is_some_and(|(d, _)| *d >= depth) {
            let (_, block) = open.pop().expect("the last one");
            let siblings = open
                .last_mut()
                .map_or(&mut *roots, |(_, b)| &mut b.children);
            siblings.push(block);
        }
    };
    for (at, out) in blocks.into_iter().enumerate() {
        let (mine, theirs) = match out.is {
            Is::Mine(mine) => (Some(mine), None),
            Is::Theirs(theirs) => (None, Some(theirs)),
            Is::Copy(_) => (None, None),
        };
        joined.mine.push(mine);
        joined.theirs.push(theirs);
        if let Is::Copy(of) = out.is {
            let of = of.and_then(|of| stands.get(&of).copied());
            joined.twice.push((of, at));
        }
        close(&mut open, out.depth);
        let mut block = DocBlock::new(out.raw);
        block.set_org(org);
        open.push((out.depth, block));
    }
    close(&mut open, 0);
    joined
}

#[derive(Clone, Copy)]
struct Block<'a> {
    depth: usize,
    leaf: &'a Leaf<'a>,
}

impl PartialEq for Block<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.depth == other.depth && self.leaf.raw == other.leaf.raw
    }
}
impl Eq for Block<'_> {}
impl Hash for Block<'_> {
    fn hash<H: Hasher>(&self, h: &mut H) {
        (self.depth, self.leaf.raw).hash(h);
    }
}

/// What a side made of one old block.
#[derive(Clone)]
struct Step {
    /// What it wrote before it: blocks of its page.
    ins: Range<usize>,
    /// The block of its page it is now.
    now: Option<usize>,
    /// The side wrote something below it.
    need: bool,
}

/// What a side did to the old page.
struct Script {
    steps: Vec<Step>,
    last: Range<usize>,
}

/// Which block one of the joined page is.
#[derive(Clone, Copy, PartialEq)]
enum Is {
    Mine(usize),
    Theirs(usize),
    /// The other version of that block of the user's page, or of the text before the first bullet.
    Copy(Option<usize>),
}

struct Out<'a> {
    depth: usize,
    raw: Cow<'a, str>,
    is: Is,
    /// Its `id::` is the user's.
    own: bool,
}

fn is_word(word: &str) -> bool {
    !word.trim().is_empty()
}

#[derive(Clone, Copy, PartialEq)]
enum Since {
    None,
    Mine,
    Theirs,
}

/// Both changes of one text, where an untouched word stands between them; else None.
fn words<'a>(o: &[&'a str], m: &[&'a str], t: &[&'a str]) -> Option<Vec<&'a str>> {
    let mut names = HashMap::new();
    let [on, mn, tn] = [o, m, t].map(|l| numbers(&mut names, l));
    let kept = |new: &[u32]| {
        let (mut pairs, found) = pairs(&on, new);
        pairs.push((o.len(), new.len()));
        found.then_some(pairs)
    };
    let (mk, tk) = (kept(&mn)?, kept(&tn)?);
    let joined = both_words([o, m, t], [&mk, &tk]);
    #[cfg(test)]
    rule_tests::words([o, m, t], [&mk, &tk], joined.is_some());
    joined
}

/// `mk`, `tk`: the words of `o` that each side kept, with both ends as the last.
fn both_words<'a>(
    [o, m, t]: [&[&'a str]; 3],
    [mk, tk]: [&[(usize, usize)]; 2],
) -> Option<Vec<&'a str>> {
    let (mut since, mut out) = (Since::None, Vec::new());
    let (mut mi, mut ti, mut ma, mut ta) = (0, 0, 0, 0);
    for at in 0..=o.len() {
        // What each wrote before this old word, if it kept the word.
        let (m_keeps, t_keeps) = (mk[mi].0 == at, tk[ti].0 == at);
        let mw = if m_keeps { &m[ma..mk[mi].1] } else { &[] };
        let tw = if t_keeps { &t[ta..tk[ti].1] } else { &[] };
        if mw == tw {
            out.extend(mw);
        } else if tw.is_empty() && since != Since::Theirs {
            since = Since::Mine;
            out.extend(mw);
        } else if mw.is_empty() && since != Since::Mine {
            since = Since::Theirs;
            out.extend(tw);
        } else {
            return None;
        }
        if at == o.len() {
            break;
        }
        match (m_keeps, t_keeps) {
            (true, true) => {
                out.push(o[at]);
                if is_word(o[at]) {
                    since = Since::None;
                }
            }
            (false, false) => {}
            (false, true) if since != Since::Theirs => since = Since::Mine,
            (true, false) if since != Since::Mine => since = Since::Theirs,
            _ => return None,
        }
        if m_keeps {
            (ma, mi) = (mk[mi].1 + 1, mi + 1);
        }
        if t_keeps {
            (ta, ti) = (tk[ti].1 + 1, ti + 1);
        }
    }
    Some(out)
}

/// Whether a new block between the same two neighbours is that block: more than half of the shorter one's words.
fn like(old: &Leaf, new: &Leaf) -> bool {
    if old.parts().id.is_some() && new.parts().id.is_some() {
        return old.parts().id == new.parts().id;
    }
    let words = |leaf| Leaf::words(leaf).into_iter().filter(|w| is_word(w));
    let mut bag = HashMap::new();
    words(old).for_each(|w| *bag.entry(w).or_insert(0usize) += 1);
    let few = words(old).count().min(words(new).count());
    let shared = words(new).filter(|w| match bag.get_mut(w) {
        Some(n) if *n > 0 => {
            *n -= 1;
            true
        }
        _ => false,
    });
    2 * shared.count() > few
}

/// Four names for each block, from the closest to the loosest: with all that stands above and below it, with what
/// stands above it, by itself, and at any depth.
fn names(page: &[Block]) -> [Vec<u64>; 4] {
    let name = |x: &dyn Fn(&mut DefaultHasher)| {
        let mut h = DefaultHasher::new();
        x(&mut h);
        h.finish()
    };
    let bare: Vec<_> = (page.iter())
        .map(|b| name(&|h| b.leaf.raw.hash(h)))
        .collect();
    let itself: Vec<_> = (page.iter().zip(&bare))
        .map(|(b, bare)| name(&|h| (b.depth, bare).hash(h)))
        .collect();
    let (mut above, mut open, mut parent) = (Vec::new(), Vec::<usize>::new(), Vec::new());
    for (i, b) in page.iter().enumerate() {
        while open.last().is_some_and(|p| page[*p].depth >= b.depth) {
            open.pop();
        }
        parent.push(open.last().copied());
        let over = open.last().map(|p| above[*p]);
        above.push(name(&|h| (itself[i], over).hash(h)));
        open.push(i);
    }
    let mut below = above.clone();
    for i in (0..page.len()).rev() {
        if let Some(p) = parent[i] {
            below[p] = name(&|h| (below[p], below[i]).hash(h));
        }
    }
    [below, above, itself, bare]
}

/// What a side did to `old`: which block is which only between two that nobody changed, never across the page.
fn script(old: &[Block], new: &[Block]) -> Script {
    let mut is = vec![None; old.len()];
    for (on, nn) in names(old).iter().zip(&names(new)) {
        regions(&is.clone(), new.len(), |o, n| {
            for (a, b) in pairs(&on[o.clone()], &nn[n.clone()]).0 {
                is[o.start + a] = Some(n.start + b);
            }
        });
    }
    // Then a block most of whose words are there.
    let empty = |b: &Block| b.leaf.parts().text.is_empty();
    regions(&is.clone(), new.len(), |o, n| {
        // A blank is told by nothing but its place: filled, or a block emptied.
        if o.len() == 1 && n.len() == 1 && (empty(&old[o.start]) || empty(&new[n.start])) {
            is[o.start] = Some(n.start);
            return;
        }
        let mut from = n.start;
        for a in o {
            let near = from..n.end.min(from + 64);
            if let Some(b) = near.clone().find(|b| like(old[a].leaf, new[*b].leaf)) {
                (is[a], from) = (Some(b), b + 1);
            }
        }
    });
    let (mut steps, mut at) = (Vec::with_capacity(old.len()), 0);
    // Where the next block of the old page that is still there stands now.
    let mut next = vec![new.len(); old.len() + 1];
    for o in (0..old.len()).rev() {
        next[o] = is[o].unwrap_or(next[o + 1]);
    }
    for o in 0..old.len() {
        // New blocks stand after the removed ones they replace; one that would come under a removed one, before it.
        let under = |b: &&Block| old[o].depth < b.depth;
        let to = is[o].unwrap_or_else(|| at + new[at..next[o]].iter().take_while(under).count());
        steps.push(Step {
            ins: at..to,
            now: is[o],
            need: false,
        });
        at = to + usize::from(is[o].is_some());
    }
    let last = at..new.len();
    let mut script = Script { steps, last };
    needs(&mut script, old, new);
    #[cfg(test)]
    rule_tests::script(&script);
    script
}

/// Calls `each` for every stretch of old and new blocks between two that `is` pairs.
fn regions(is: &[Option<usize>], news: usize, mut each: impl FnMut(Range<usize>, Range<usize>)) {
    let (mut o, mut n) = (0, 0);
    for (at, next) in is.iter().copied().chain([Some(news)]).enumerate() {
        if let Some(next) = next {
            if o < at && n < next {
                each(o..at, n..next);
            }
            (o, n) = (at + 1, next + 1);
        }
    }
}

/// Marks the blocks a side wrote below: its page read from the end, `below` the last open depth.
fn needs(script: &mut Script, old: &[Block], new: &[Block]) {
    let first = |r: &Range<usize>| new[r.clone()].first().map(|b| b.depth);
    let mut below = first(&script.last).unwrap_or(0);
    for (step, old) in script.steps.iter_mut().zip(old).rev() {
        if let Some(now) = step.now.map(|now| &new[now]) {
            if now.depth < below {
                (step.need, below) = (true, now.depth);
            } else if now != old {
                below = now.depth;
            }
        }
        below = first(&step.ins).unwrap_or(below);
    }
}

/// The open blocks of a side's page: the depth each has there, and in the joined page.
#[derive(Default)]
struct Stack(Vec<(usize, usize)>);

impl Stack {
    /// Where a block of depth `depth` on the side's page stands.
    fn follow(&mut self, depth: usize) -> usize {
        while self.0.last().is_some_and(|top| depth <= top.0) {
            self.0.pop();
        }
        self.0.last().map_or(depth, |(a, r)| r + (depth - a))
    }

    fn push(&mut self, depth: usize, is: usize) {
        self.follow(depth);
        self.0.push((depth, is));
    }

    fn run<'a>(&mut self, blocks: &[Block<'a>]) -> Vec<Block<'a>> {
        let one = |b: &Block<'a>| {
            let depth = self.follow(b.depth);
            self.push(b.depth, depth);
            Block { depth, ..*b }
        };
        blocks.iter().map(one).collect()
    }
}

/// A block with all below it, one after the other.
fn trees<'a, 'b>(blocks: &'b [Block<'a>]) -> Vec<&'b [Block<'a>]> {
    let (mut out, mut rest) = (Vec::new(), blocks);
    while let Some(first) = rest.first() {
        let below = rest[1..].iter().take_while(|b| first.depth < b.depth);
        let (tree, after) = rest.split_at(1 + below.count());
        out.push(tree);
        rest = after;
    }
    out
}

/// What both wrote at one place; `at` is where that starts on each side's page.
fn gap<'a>([mine, theirs]: [&[Block<'a>]; 2], at: [usize; 2], out: &mut Vec<Out<'a>>) {
    let ms = trees(mine);
    let mut from = at[1];
    let mut ts: Vec<_> = (trees(theirs).into_iter())
        .map(|t| {
            from += t.len();
            (from - t.len(), t)
        })
        .collect();
    let mut spare: HashMap<&[Block], usize> = HashMap::new();
    ms.iter().for_each(|t| *spare.entry(t).or_default() += 1);
    ts.retain(|(_, t)| match spare.get_mut(t) {
        Some(n) if *n > 0 => {
            *n -= 1;
            false
        }
        _ => true,
    });
    // Deeper trees first, so that none gets a new parent; of equals the user's first.
    let (mut ts, mut at) = (ts.into_iter().peekable(), at[0]);
    let theirs = |(from, t): (usize, &[Block<'a>]), out: &mut Vec<Out<'a>>| {
        out.extend((from..).zip(t).map(|(at, b)| Out::of(b, Is::Theirs(at))));
    };
    for m in ms {
        while let Some(t) = ts.next_if(|(_, t)| t[0].depth > m[0].depth) {
            theirs(t, out);
        }
        for b in m {
            out.push(Out::of(b, Is::Mine(at)));
            at += 1;
        }
    }
    ts.for_each(|t| theirs(t, out));
}

impl<'a> Out<'a> {
    /// A block as a side has it.
    fn of(b: &Block<'a>, is: Is) -> Self {
        Out {
            depth: b.depth,
            raw: Cow::Borrowed(b.leaf.raw),
            is,
            own: matches!(is, Is::Mine(_)),
        }
    }
}

fn pick<T: PartialEq>(old: T, mine: T, theirs: T) -> T {
    if mine == old {
        theirs
    } else {
        mine
    }
}

/// Each thing that stands once: the program's only where the user left it alone.
fn once(o: &Leaf, m: &Leaf, t: &Leaf) -> Vec<(Thing, Said)> {
    let get = |b: &Leaf, k: &Thing| {
        let mut said = b.parts().once.iter();
        said.find(|(key, _)| key == k).map(|(_, v)| v.clone())
    };
    let keys = |b: &'_ Leaf| (b.parts().once.iter().map(|(k, _)| k.clone())).collect::<Vec<_>>();
    let mut all = keys(m);
    all.extend(keys(t).into_iter().filter(|k| get(m, k).is_none()));
    (all.into_iter())
        .filter_map(|k| pick(get(o, &k), get(m, &k), get(t, &k)).map(|v| (k, v)))
        .collect()
}

/// A block both have. Where the changes of its text do not go together it stands in both versions.
fn both<'a>([o, m, t]: [&Block<'a>; 3], depth: usize, at: usize, out: &mut Vec<Out<'a>>) {
    let (o, m, t) = (o.leaf, m.leaf, t.leaf);
    let mut push = |raw, is, own| {
        out.push(Out {
            depth,
            raw,
            is,
            own,
        })
    };
    if m.raw == t.raw || t.raw == o.raw {
        return push(Cow::Borrowed(m.raw), Is::Mine(at), true);
    }
    let [oid, mid, tid] = [o, m, t].map(|b| b.parts().id.as_deref());
    let id = pick(oid, mid, tid);
    if m.raw == o.raw {
        return push(Cow::Borrowed(t.raw), Is::Mine(at), id == mid);
    }
    let [ot, mt, tt] = [o, m, t].map(|b| &b.parts().text);
    let once = once(o, m, t);
    let joined = if mt == tt || tt == ot {
        m.saying(&m.words(), &once, id)
    } else if mt == ot {
        t.saying(&t.words(), &once, id)
    } else {
        words(&o.words(), &m.words(), &t.words()).and_then(|text| m.saying(&text, &once, id))
    };
    if let Some(raw) = joined {
        return push(Cow::Owned(raw), Is::Mine(at), id == mid);
    }
    match m.saying(&m.words(), &once, id) {
        Some(raw) => push(Cow::Owned(raw), Is::Mine(at), id == mid),
        None => push(Cow::Borrowed(m.raw), Is::Mine(at), true),
    }
    push(Cow::Owned(t.without_id()), Is::Copy(Some(at)), false);
}

fn merge<'a>([old, mine, theirs]: [&[Block<'a>]; 3], m: &Script, t: &Script) -> Vec<Out<'a>> {
    let (mut sm, mut st, mut out) = (Stack::default(), Stack::default(), Vec::new());
    let new = |sm: &mut Stack, st: &mut Stack, m: &Range<usize>, t: &Range<usize>, out: &mut _| {
        let (ms, ts) = (sm.run(&mine[m.clone()]), st.run(&theirs[t.clone()]));
        gap([&ms, &ts], [m.start, t.start], out);
    };
    for ((o, m), t) in old.iter().zip(&m.steps).zip(&t.steps) {
        new(&mut sm, &mut st, &m.ins, &t.ins, &mut out);
        match (m.now, t.now) {
            (None, None) => {}
            (Some(at), Some(there)) => {
                let (x, y) = (&mine[at], &theirs[there]);
                let depth = pick(o.depth, x.depth, y.depth);
                both([o, x, y], depth, at, &mut out);
                sm.push(x.depth, depth);
                st.push(y.depth, depth);
            }
            (one, other) => {
                let (stack, page, step, is) = match one {
                    Some(at) => (&mut sm, mine, m, Is::Mine(at)),
                    None => (&mut st, theirs, t, Is::Theirs(other.unwrap_or_default())),
                };
                let x = &page[one.or(other).expect("one of the two")];
                let depth = stack.follow(x.depth);
                if step.need || x.leaf.raw != o.leaf.raw {
                    out.push(Out::of(&Block { depth, ..*x }, is));
                }
                stack.push(x.depth, depth);
            }
        }
    }
    new(&mut sm, &mut st, &m.last, &t.last, &mut out);
    uniq(
        place(out),
        (mine.iter().chain(theirs).next()).is_some_and(|b| b.leaf.org),
    )
}

/// A second version waits until the children of the first have passed.
fn place(all: Vec<Out>) -> Vec<Out> {
    let (mut held, mut out): (Vec<Out>, _) = (Vec::new(), Vec::with_capacity(all.len()));
    for o in all {
        if matches!(o.is, Is::Copy(_)) {
            held.push(o);
            continue;
        }
        while held.last().is_some_and(|h| o.depth <= h.depth) {
            out.extend(held.pop());
        }
        out.push(o);
    }
    out.extend(held.into_iter().rev());
    out
}

/// An `id::` stands once: the user's block has it.
fn uniq(mut out: Vec<Out>, org: bool) -> Vec<Out> {
    let id = |o: &Out| {
        let may = o.raw.lines().any(|line| {
            let name = line.trim_start_matches([' ', '\t', ':']).get(..2);
            name.is_some_and(|name| name.eq_ignore_ascii_case("id"))
        });
        may.then(|| Leaf::new(&o.raw, org, false).parts().id.clone())
            .flatten()
    };
    let others: Vec<_> = (0..out.len())
        .filter(|at| !out[*at].own)
        .filter_map(|at| Some((at, id(&out[at])?)))
        .collect();
    if others.is_empty() {
        return out;
    }
    let mut seen: HashSet<String> = out.iter().filter(|o| o.own).filter_map(id).collect();
    for (at, id) in others {
        if !seen.insert(id) {
            let raw = Leaf::new(&out[at].raw, org, false).without_id();
            out[at].raw = Cow::Owned(raw);
        }
    }
    out
}

/// The blocks with both changes. One side changed nothing: the other side as it is.
fn join<'a>(old: &[Block<'a>], mine: &[Block<'a>], theirs: &[Block<'a>]) -> Vec<Out<'a>> {
    if mine == old {
        let one = |(at, b)| Out::of(b, Is::Theirs(at));
        theirs.iter().enumerate().map(one).collect()
    } else if theirs == old || theirs == mine {
        let one = |(at, b)| Out::of(b, Is::Mine(at));
        mine.iter().enumerate().map(one).collect()
    } else {
        let (m, t) = (script(old, mine), script(old, theirs));
        merge([old, mine, theirs], &m, &t)
    }
}

/// The text before the first bullet with both changes. The program's second version of it becomes the first bullet.
fn join_first(o: &Leaf, m: &Leaf, t: &Leaf) -> (String, Option<String>) {
    if t.raw == o.raw || t.raw == m.raw {
        return (m.raw.to_owned(), None);
    }
    if m.raw == o.raw {
        return (t.raw.to_owned(), None);
    }
    let [ot, mt, tt] = [o, m, t].map(|b| &b.parts().text);
    let (from, text) = if tt == ot || tt == mt {
        (m, Some(m.words()))
    } else if mt == ot || mt.is_empty() {
        (t, Some(t.words()))
    } else if tt.is_empty() {
        (m, Some(m.words()))
    } else {
        (m, words(&o.words(), &m.words(), &t.words()))
    };
    let once = once(o, m, t);
    if let Some(raw) = text.and_then(|text| from.saying(&text, &once, None)) {
        return (raw, None);
    }
    // The user's text with the program's properties; when these do not go with it, all the program wrote is that bullet.
    match m.saying(&m.words(), &once, None) {
        Some(first) => (first, Some(tt.clone())),
        None => (m.raw.to_owned(), Some(t.raw.to_owned())),
    }
}

/// Two texts of one page of which no common older text is known: begun in two places. What stands in both stands once,
/// everything else of both stays, the user's first.
fn begun_twice<'a>(mine: &[Block<'a>], theirs: &[Block<'a>]) -> Vec<Out<'a>> {
    let (mut old, mut ms, mut ts) = (Vec::new(), Vec::new(), Vec::new());
    let (mut m_at, mut t_at, mut like) = (0, 0, HashMap::new());
    for (at, step) in script(mine, theirs).steps.iter().enumerate() {
        let Some(there) = step.now else { continue };
        if theirs[there] != mine[at] {
            like.insert(there, at);
            continue;
        }
        old.push(mine[at]);
        for (steps, from, now) in [(&mut ms, &mut m_at, at), (&mut ts, &mut t_at, there)] {
            steps.push(Step {
                ins: *from..now,
                now: Some(now),
                need: false,
            });
            *from = now + 1;
        }
    }
    let script = |steps, last| Script { steps, last };
    let (m, t) = (script(ms, m_at..mine.len()), script(ts, t_at..theirs.len()));
    let mut out = merge([&old, mine, theirs], &m, &t);
    for o in &mut out {
        if let Is::Theirs(there) = o.is {
            o.is = (like.get(&there)).map_or(o.is, |mine| Is::Copy(Some(*mine)));
        }
    }
    out
}
