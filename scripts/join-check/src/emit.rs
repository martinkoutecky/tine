//! One line of numbers for each join: the three pages, what the diff chose, what the parser answered, the result.
//! `docs/block-text-model/lean/Check.lean` computes the page by the proved rule and compares.
use crate::blocks::Rng;
use crate::search::{doc, three, Made, Page};
use std::collections::HashMap;
use std::io::Write;
use tine_text::block_regions::parse;
use tine_text::join::join_page;
use tine_text::join_trace::SEEN;

#[derive(Default)]
struct Names { texts: Vec<String>, at: HashMap<String, i64>, words: HashMap<String, i64> }
impl Names {
    fn text(&mut self, raw: &str) -> i64 {
        if let Some(n) = self.at.get(raw) { return *n }
        self.texts.push(raw.to_owned());
        self.at.insert(raw.to_owned(), self.texts.len() as i64 - 1);
        self.texts.len() as i64 - 1
    }
    /// 0 a line end, odd a blank, even a word.
    fn word(&mut self, w: &str) -> i64 {
        if w == "\n" { return 0 }
        let next = 2 * (self.words.len() as i64 + 1);
        *self.words.entry(w.to_owned()).or_insert(next + i64::from(w.trim().is_empty()))
    }
}

fn line(out: &mut impl Write, old: Option<&Page>, mine: &Page, theirs: &Page, org: bool) {
    let [m, t] = [mine, theirs].map(|p| doc(p, org));
    let o = old.map(|p| doc(p, org));
    join_page(o.as_ref(), &m, &t);
    let seen = SEEN.take();
    let (mut names, mut v) = (Names::default(), vec![i64::from(old.is_none())]);
    let side = |p: &Page| std::iter::once((0, p.0.clone().unwrap_or_default())).chain(p.1.iter().cloned()).collect::<Vec<_>>();
    for p in [seen.old.clone(), side(mine), side(theirs)] {
        v.push(p.len() as i64);
        for (d, raw) in &p { v.push(*d as i64); v.push(names.text(raw)) }
    }
    let opt = |x: &Option<usize>| x.map_or(-1, |x| x as i64);
    for (now, under) in &seen.sides { v.extend(now.iter().map(opt)); v.extend(under.iter().map(|u| i64::from(*u))) }
    // What both wrote alike: the program's block that a new one of yours is.
    let old = |x: usize| seen.sides[0].0.contains(&Some(x));
    let twin = |x: usize| seen.at.iter().find(|at| at[0] == Some(x) && !old(x)).and_then(|at| at[1]);
    v.extend((0..mine.1.len() + 1).map(|x| opt(&twin(x))));
    let mut w = vec![seen.joins.len() as i64];
    for j in &seen.joins {
        w.extend(j.texts.iter().map(|t| names.text(t)));
        for list in &j.words { w.push(list.len() as i64); w.extend(list.iter().map(|x| names.word(x))) }
        for kept in &j.kept { w.extend(kept.iter().map(opt)) }
        match &j.joined {
            None => w.push(-1),
            Some(list) => { w.push(list.len() as i64); w.extend(list.iter().map(|x| names.word(x))); w.push(if j.right { names.text(&list.concat()) } else { -1 }) }
        }
    }
    let mut x = vec![seen.out.len() as i64];
    for (d, raw, second, look) in &seen.out { x.extend([*d as i64, names.text(raw), second.as_ref().map_or(-1, |s| names.text(s)), i64::from(*look)]) }
    let mut ids = HashMap::new();
    let mut at = 0;
    let mut y = Vec::new();
    while at < names.texts.len() {
        let raw = names.texts[at].clone();
        let r = parse(&raw, org);
        let id = r.id.as_ref().map_or(-1, |i| { let n = ids.len() as i64; *ids.entry(i.value.clone()).or_insert(n) });
        y.extend([id, names.text(&r.strip_primary_id(&raw, org))]);
        at += 1;
    }
    v.push(names.texts.len() as i64);
    v.extend(y);
    v.extend(w);
    v.extend(x);
    let mut s = String::new();
    for n in v { s += &n.to_string(); s.push(' ') }
    writeln!(out, "{s}").unwrap();
}

/// All pages of at most three blocks made of few texts, with every pair of single changes (one of `parts` parts).
pub fn small(part: usize, parts: usize, out: &mut impl Write) {
    let texts = ["", "a b", "a c b", "b\nid:: i"];
    let mut olds: Vec<Vec<(usize, String)>> = vec![vec![]];
    for _ in 0..3 {
        for p in olds.clone() {
            for d in 1..=p.last().map_or(1, |b| b.0 + 1) { for t in texts { let mut q = p.clone(); q.push((d, t.to_owned())); olds.push(q) } }
        }
    }
    olds.sort();
    olds.dedup();
    let near = |p: &[(usize, String)]| {
        let mut all = vec![p.to_vec()];
        for at in 0..=p.len() { for d in 1..=at.checked_sub(1).map_or(1, |x| p[x].0 + 1) { for t in ["", "a b", "n\nid:: i"] { let mut q = p.to_vec(); q.insert(at, (d, t.into())); all.push(q) } } }
        for at in 0..p.len() {
            let mut q = p.to_vec();
            let b = q.remove(at);
            all.push(q.clone());
            for to in 0..=q.len() { let mut r = q.clone(); r.insert(to, b.clone()); all.push(r) }
            for t in ["", "a b", "x b", "a c b n", "b", "x", "a b\ns:: 1", "a c\ns:: 2"] { let mut q = p.to_vec(); q[at].1 = t.into(); all.push(q) }
            for d in [b.0.saturating_sub(1).max(1), b.0 + 1] { let mut q = p.to_vec(); q[at].0 = d; all.push(q) }
        }
        // As the reader gives it: no depth jumps.
        for q in &mut all { let mut last = 0; for b in q.iter_mut() { b.0 = b.0.min(last + 1); last = b.0 } }
        all.sort();
        all.dedup();
        all
    };
    let firsts = [None, Some("t:: 1"), Some("t:: 2\nu:: 1"), Some("t:: 1\nid:: i")].map(|f| f.map(str::to_owned));
    let mut n = 0;
    for old in &olds {
        let all = near(old);
        for m in &all {
            for t in &all {
                n += 1;
                // Pages of three blocks: every seventh pair.
                if (n / if old.len() < 3 { 1 } else { 7 }) % parts != part || old.len() == 3 && n % 7 != 0 { continue }
                let f = |k: usize| if n % 5 == 0 { firsts[(n / k) % 4].clone() } else { None };
                let (o, m, t) = ((f(5), old.clone()), (f(20), m.clone()), (f(80), t.clone()));
                line(out, (n % 6 != 0).then_some(&o), &m, &t, false);
            }
        }
    }
}

/// Random edits of larger pages, in Markdown and Org.
pub fn random(seed: u64, count: usize, out: &mut impl Write) {
    let mut r = Rng(seed);
    for k in 0..count {
        let org = r.to(3) == 0;
        let [old, m, t, _] = three(&mut Made { r: &mut r, n: 0, org });
        line(out, (k % 8 != 0).then_some(&old), &m, &t, org);
    }
}
