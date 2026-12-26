//! Pages whose blocks say much the same, as a user's tasks do, some of them
//! equal: the test knows each block by a number, whatever it says.

use crate::page_cases::{read, rows, Rng};
use std::collections::{BTreeMap, BTreeSet};
use tine_base::format::Format;
use tine_text::page_join::join_files;
use tine_text::text_merge::{join_text, Piece};

/// A page whose blocks the test knows by number, whatever they say.
#[derive(Clone, Debug, PartialEq)]
struct B {
    id: usize,
    depth: usize,
    text: String,
}

const VERBS: &[&str] = &["call", "pay", "ask"];
const NAMES: &[&str] = &["Ann", "Bob", "Eve", "Joe"];
const ENDS: &[&str] = &["today", "now", "please", "soon"];

fn task(r: &mut Rng) -> String {
    let state = ["", "TODO "][r.below(2)];
    match r.below(8) {
        1 => "same".into(),
        2 => NAMES[r.below(4)].into(),
        _ => format!(
            "{state}{} {} {}",
            VERBS[r.below(3)],
            NAMES[r.below(4)],
            ENDS[r.below(4)]
        ),
    }
}

fn subtree(p: &[B], at: usize) -> usize {
    at + 1
        + p[at + 1..]
            .iter()
            .take_while(|b| b.depth > p[at].depth)
            .count()
}

fn mend(p: &mut [B]) -> bool {
    let mut deepest = 1;
    for b in p {
        if b.depth > deepest {
            return false;
        }
        deepest = b.depth + 1;
    }
    true
}

fn act(r: &mut Rng, was: &[B], next: &mut usize) -> Vec<B> {
    let mut p = was.to_vec();
    for _ in 0..1 + r.below(3) {
        let mut q = p.clone();
        if q.is_empty() || r.below(5) == 0 {
            let at = r.below(q.len() + 1);
            let depth = if at == 0 {
                1
            } else {
                q[at - 1].depth + r.below(2)
            };
            *next += 1;
            q.insert(
                at,
                B {
                    id: *next,
                    depth,
                    text: task(r),
                },
            );
        } else {
            let at = r.below(q.len());
            let end = subtree(&q, at);
            match r.below(6) {
                0 => drop(q.drain(at..end)),
                1 => {
                    let part: Vec<_> = q.drain(at..end).collect();
                    let to = r.below(q.len() + 1);
                    q.splice(to..to, part);
                }
                2 => {
                    let t = &mut q[at].text;
                    *t = match t.strip_prefix("TODO ") {
                        Some(rest) => format!("DONE {rest}"),
                        None => format!("TODO {t}"),
                    };
                }
                _ => {
                    let mut words: Vec<String> = q[at].text.split(' ').map(str::to_owned).collect();
                    let new = [NAMES, ENDS][r.below(2)][r.below(4)].to_owned();
                    let i = r.below(words.len() + 1);
                    if i == words.len() {
                        words.push(new);
                    } else if !["TODO", "DONE"].contains(&&*words[i]) {
                        words[i] = new;
                    }
                    q[at].text = words.join(" ").trim().to_owned();
                }
            }
        }
        let empty = |b: &B| ["", "TODO", "DONE"].contains(&b.text.trim());
        if mend(&mut q) && !q.iter().any(empty) {
            p = q;
        }
    }
    p
}

fn text_of(p: &[B], org: bool) -> String {
    p.iter()
        .map(|b| match org {
            true => format!("{} {}\n", "*".repeat(b.depth), b.text),
            false => format!("{}- {}\n", "\t".repeat(b.depth - 1), b.text),
        })
        .collect()
}

/// Each block's text with those of all it stands under, sorted.
fn paths(rows: &[(usize, String)]) -> Vec<String> {
    let mut open: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for (depth, text) in rows {
        open.truncate(depth - 1);
        open.push(text.trim_end().to_owned());
        out.push(open.join(" / ").trim().to_owned());
    }
    out.sort();
    out
}

fn up(p: &[B], at: usize) -> Option<usize> {
    p[..at]
        .iter()
        .rev()
        .find(|b| b.depth < p[at].depth)
        .map(|b| b.id)
}

/// What the two sides did, by the blocks' numbers: `Err` when one block was
/// changed by both, or removed by one and changed by the other.
fn ideal(was: &[B], a: &[B], b: &[B], org: bool) -> Result<Vec<String>, &'static str> {
    type Of = BTreeMap<usize, (Option<usize>, String)>;
    let of = |p: &[B]| -> Of {
        (0..p.len())
            .map(|i| (p[i].id, (up(p, i), p[i].text.clone())))
            .collect()
    };
    let (w, a, b) = (of(was), of(a), of(b));
    let mut out = Of::new();
    let ids: BTreeSet<_> = w.keys().chain(a.keys()).chain(b.keys()).copied().collect();
    for id in ids {
        match (w.get(&id), a.get(&id), b.get(&id)) {
            (None, Some(x), _) | (None, None, Some(x)) => drop(out.insert(id, x.clone())),
            (Some(_), None, None) | (None, None, None) => {}
            (Some(w), Some(x), None) | (Some(w), None, Some(x)) => {
                if w != x {
                    return Err("removed and changed");
                }
            }
            (Some(w), Some(x), Some(y)) => {
                let mut text = String::new();
                for piece in join_text(&w.1, &x.1, &y.1, org) {
                    match piece {
                        Piece::Settled(piece) => text += &piece,
                        Piece::Disputed { .. } => return Err("text by both"),
                    }
                }
                if w.0 != x.0 && w.0 != y.0 && x.0 != y.0 {
                    return Err("moved by both");
                }
                let up = if x.0 == w.0 { y.0 } else { x.0 };
                out.insert(id, (up, text));
            }
        }
    }
    let mut paths = Vec::new();
    for id in out.keys() {
        let (mut path, mut at) = (Vec::new(), Some(*id));
        while let Some(id) = at {
            let Some((over, text)) = out.get(&id) else {
                return Err("under a removed one");
            };
            path.push(text.trim_end().to_owned());
            if path.len() > 50 {
                return Err("under itself");
            }
            at = *over;
        }
        path.reverse();
        paths.push(path.join(" / ").trim().to_owned());
    }
    paths.sort();
    Ok(paths)
}

/// Whether a block that said `old` says enough of it to be the same one.
fn same(old: &str, new: &str) -> bool {
    let words = |text: &str| -> Vec<String> {
        let words = text.split_whitespace().map(str::to_owned);
        words
            .filter(|word| !["TODO", "DONE"].contains(&&**word))
            .collect()
    };
    let (old, mut left) = (words(old), words(new));
    let len = old.len().max(left.len());
    let shared = old.iter().filter(|word| {
        let at = left.iter().position(|new| new == *word);
        at.map(|at| left.remove(at)).is_some()
    });
    2 * shared.count() >= len
}

/// The same page of a side, where a block that says what one of `was` did in
/// its place, or else anywhere, is that one, and then one that says much of it:
/// the files cannot tell. Of several, the first or the `last` is;
/// `moved`: before that, the one it was made of.
fn unchanged(was: &[B], side: &[B], anywhere: bool, last: bool, moved: bool) -> Vec<B> {
    let key = |p: &[B], at: usize| -> String {
        let mut path = vec![p[at].text.trim()];
        let mut over = at;
        while !anywhere && p[over].depth > 1 {
            over = (0..over).rfind(|up| p[*up].depth < p[over].depth).unwrap();
            path.push(p[over].text.trim());
        }
        path.join(" / ")
    };
    let mut free: Vec<_> = (0..was.len()).map(|at| (key(was, at), &was[at])).collect();
    let mut out = side.to_vec();
    let mut order: Vec<_> = (0..side.len()).collect();
    if last {
        free.reverse();
        order.reverse();
    }
    let mut lost = Vec::new();
    for at in order {
        let text = key(side, at);
        match free.iter().position(|(old, _)| *old == text) {
            Some(same) => out[at].id = free.remove(same).1.id,
            None => lost.push(at),
        }
    }
    for at in lost {
        let id = |(_, old): &(String, &B)| old.id == side[at].id;
        let like = |(_, old): &(String, &B)| same(&old.text, &side[at].text);
        let (id, like) = (free.iter().position(id), free.iter().position(like));
        match if moved { id.or(like) } else { like.or(id) } {
            Some(old) => out[at].id = free.remove(old).1.id,
            None if was.iter().any(|old| old.id == side[at].id) => out[at].id += 5000,
            None => {}
        }
    }
    out
}

/// A block that kept less than half its words is another one, and one that both
/// added in one place is the same.
fn apart(was: &[B], a: &mut [B], b: &mut [B]) {
    for (side, by) in [(&mut *a, 1000), (&mut *b, 2000)] {
        for block in side {
            let old = was.iter().find(|old| old.id == block.id);
            if old.is_some_and(|old| !same(&old.text, &block.text)) {
                block.id += by;
            }
        }
    }
    let new = |p: &[B], at: usize| was.iter().all(|old| old.id != p[at].id);
    for at in (0..b.len()).filter(|at| new(b, *at)).collect::<Vec<_>>() {
        let twin = (0..a.len()).filter(|other| new(a, *other)).find(|other| {
            let taken = b.iter().any(|b| b.id == a[*other].id);
            !taken && a[*other].text.trim() == b[at].text.trim() && up(a, *other) == up(b, at)
        });
        if let Some(twin) = twin {
            b[at].id = a[twin].id;
        }
    }
}

/// A page joined without a question is what the two sides did, or what one of
/// the histories the same files can have come from makes of it.
#[test]
fn a_change_never_lands_in_a_block_that_says_much_the_same() {
    let cases = std::env::var("TINE_JOIN_CASES").ok();
    let cases = cases.map_or(3_000, |n| n.parse().unwrap());
    let mut kinds = BTreeMap::<&str, (usize, String)>::new();
    let (mut asked, mut unsure) = (0, 0);
    for seed in 1..=cases {
        let mut r = Rng(u64::wrapping_mul(seed, 0x9e37_79b9_7f4a_7c15) | 1);
        let org = seed % 4 == 0;
        let (mut was, mut next) = (vec![], 0);
        for _ in 0..1 + r.below(5) {
            let depth = was.last().map_or(1, |b: &B| 1 + r.below(b.depth + 1));
            next += 1;
            let (id, text) = (next, task(&mut r));
            was.push(B { id, depth, text });
        }
        let a = act(&mut r, &was, &mut next);
        let b = act(&mut r, &was, &mut next);
        let [w, m, t] = [&was, &a, &b].map(|p| text_of(p, org));
        let format = if org { Format::Org } else { Format::Md };
        let (page, left) = join_files(format, &w, &m, &t);
        if left.is_some() {
            asked += 1;
            continue;
        }
        let got = paths(&rows(&read(&page, org)));
        let all = |side: &Vec<B>| {
            let mut all = vec![side.clone()];
            for how in 0..8 {
                all.push(unchanged(&was, side, how & 1 > 0, how & 2 > 0, how & 4 > 0));
            }
            all
        };
        let mut wants = Vec::new();
        for a in all(&a) {
            for b in all(&b) {
                let (mut a, mut b) = (a.clone(), b);
                apart(&was, &mut a, &mut b);
                wants.push(ideal(&was, &a, &b, org));
            }
        }
        if wants.iter().any(|want| want.as_ref() == Ok(&got)) {
            continue;
        }
        // A block a side wrote beside one that says the same, or that both
        // wrote: which one a side then moved or removed has more answers than
        // are tried here.
        let times = |p: &[B], text: &str| p.iter().filter(|b| b.text.trim() == text).count();
        let again = |side: &[B]| {
            let mut texts = was.iter().map(|b| b.text.trim());
            texts.any(|text| times(side, text) > times(&was, text))
        };
        let new = |b: &B| times(&was, b.text.trim()) == 0 && times(&a, b.text.trim()) > 0;
        if again(&a) || again(&b) || b.iter().any(new) {
            unsure += 1;
            continue;
        }
        let kind = match &wants[1] {
            Err(why) => *why,
            Ok(want) if want.len() > got.len() => "fewer blocks",
            Ok(want) if want.len() < got.len() => "more blocks",
            Ok(_) => "another place or text",
        };
        let shown = format!(
            "seed {seed}\nbefore\n{w}mine\n{m}theirs\n{t}joined\n{page}wanted {:?}\n",
            wants[1]
        );
        let kind = kinds.entry(kind).or_default();
        kind.0 += 1;
        if kind.1.is_empty() || shown.len() < kind.1.len() {
            kind.1 = shown;
        }
    }
    println!("{cases} pairs, {asked} asked, {unsure} not explained");
    for (kind, (times, shown)) in &kinds {
        println!("==== {times} times {kind}\n{shown}");
    }
    assert!(kinds.is_empty() && unsure <= 1 + cases / 5000);
}
