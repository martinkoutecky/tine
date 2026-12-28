//! Pages as lists of blocks with their depth, and the random numbers of the search.
use tine_text::{DocBlock, Document};

pub struct Rng(pub u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    pub fn to(&mut self, n: usize) -> usize { (self.next() % n.max(1) as u64) as usize }
    pub fn one<'a, T>(&mut self, l: &'a [T]) -> &'a T { &l[self.to(l.len())] }
}

pub fn document(blocks: &[(usize, String)], first: Option<String>, org: bool) -> Document {
    fn tree(it: &mut std::iter::Peekable<std::slice::Iter<(usize, String)>>, depth: usize, org: bool) -> Vec<DocBlock> {
        let mut out = Vec::new();
        while let Some((d, raw)) = it.next_if(|b| b.0 > depth) {
            let mut b = DocBlock::new(raw.clone());
            b.set_org(org);
            b.children = tree(it, *d, org);
            out.push(b);
        }
        out
    }
    Document { pre_block: first, roots: tree(&mut blocks.iter().peekable(), 0, org), org }
}
pub fn flat(d: &Document) -> Vec<(usize, String)> {
    fn walk(l: &[DocBlock], depth: usize, out: &mut Vec<(usize, String)>) {
        for b in l { out.push((depth, b.raw().to_owned())); walk(&b.children, depth + 1, out) }
    }
    let mut out = Vec::new();
    walk(&d.roots, 1, &mut out);
    out
}
/// Blocks under a bullet of which their own side had not one word there, without the notice. Asked of the made words, each
/// of which has a number of its own; a state and a common word (`v7`) have none.
pub fn silent(sides: [&[(usize, String)]; 2], seen: &tine_text::join_trace::Seen, look: &[usize]) -> usize {
    let up = |depths: &[usize], k: usize| (1..k).rev().find(|p| depths[*p] < depths[k]);
    let says = |raw: &str| raw.split_whitespace().filter(|w| !w.starts_with('v') && w.bytes().any(|c| c.is_ascii_digit())).map(str::to_owned).collect::<std::collections::HashSet<_>>();
    let pages = sides.map(|p| std::iter::once(0).chain(p.iter().map(|b| b.0)).collect::<Vec<_>>());
    let out: Vec<usize> = seen.out.iter().map(|o| o.0).collect();
    // `look` counts second versions too: they stand after what is under their first.
    let told = |k: usize| { let before = (0..k).filter(|j| seen.out[*j].2.is_some() && (*j + 1..=k).any(|i| out[i] <= out[*j])).count(); look.contains(&(k + before)) };
    (1..out.len()).filter(|k| {
        let foreign = |s: usize| seen.at[*k][s].map(|x| match (up(&out, *k), up(&pages[s], x)) {
            (Some(u), Some(p)) => { let (a, b) = (says(&sides[s][p - 1].1), says(&seen.out[u].1)); !a.is_empty() && a.is_disjoint(&b) }
            (u, p) => u.is_some() != p.is_some(),
        });
        let (m, t) = (foreign(0), foreign(1));
        m.or(t) == Some(true) && t.or(m) == Some(true) && !told(*k)
    }).count()
}
